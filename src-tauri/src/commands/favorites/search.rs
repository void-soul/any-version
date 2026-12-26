//! 收藏本地多字段检索：不调用任何额外模型或向量服务。

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::Value;

use super::db::{self, FavoriteRow};
use super::search_terms::{build_plan, score_candidate, SearchCandidate};

const CONTENT_EXCERPT_CHARS: usize = 2000;
const DEFAULT_LIMIT: usize = 10;
const MAX_LIMIT: usize = 20;
const TOOL_RESULT_CHAR_LIMIT: usize = 3000;
const DESC_CHAR_LIMIT: usize = 60;

fn resolve_category(tag: &str) -> Option<i64> {
    let tag = tag.trim();
    if tag.is_empty() {
        return None;
    }
    let leaf = tag.rsplit('/').next().unwrap_or(tag).trim();
    db::with_conn(|conn| {
        if let Some(id) = db::find_category_by_name(conn, tag)? {
            return Ok(Some(id));
        }
        Ok(db::find_category_by_name(conn, leaf)?)
    })
    .ok()
    .flatten()
}

fn collect_candidates<P: rusqlite::Params>(
    conn: &Connection,
    sql: &str,
    params: P,
) -> Result<Vec<SearchCandidate>, String> {
    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("查询收藏失败: {e}"))?;
    let rows = stmt
        .query_map(params, |row| {
            Ok(SearchCandidate {
                row: FavoriteRow {
                    id: row.get(0)?,
                    source: row.get(1)?,
                    external_id: row.get(2)?,
                    url: row.get(3)?,
                    title: row.get(4)?,
                    subtitle: row.get(5)?,
                    description: row.get(6)?,
                    status: row.get(7)?,
                    checked_at: row.get(8)?,
                    ai_locked: row.get::<_, i64>(9)? != 0,
                    ai_model: row.get(10)?,
                    created_at: row.get(11)?,
                    updated_at: row.get(12)?,
                    favorited_at: row.get(13)?,
                    is_starred: row.get::<_, i64>(14)? != 0,
                    tags: Vec::new(),
                },
                content: row.get(15)?,
            })
        })
        .map_err(|e| format!("读取收藏失败: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| format!("读取收藏行失败: {e}"))?);
    }
    attach_tags(conn, &mut out)?;
    Ok(out)
}

fn attach_tags(conn: &Connection, items: &mut Vec<SearchCandidate>) -> Result<(), String> {
    let mut stmt = conn
        .prepare(
            "SELECT ic.favorite_id, c.name FROM favorite_item_category ic \
             JOIN favorite_category c ON c.id=ic.category_id ORDER BY c.name",
        )
        .map_err(|e| format!("查询收藏分类失败: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| format!("读取收藏分类失败: {e}"))?;
    let mut map: HashMap<i64, Vec<String>> = HashMap::new();
    for row in rows {
        let (id, tag) = row.map_err(|e| format!("读取收藏分类失败: {e}"))?;
        map.entry(id).or_default().push(tag);
    }
    for item in items.iter_mut() {
        item.row.tags = map.remove(&item.row.id).unwrap_or_default();
    }
    Ok(())
}

fn list_candidates(
    category_ids: Option<&[i64]>,
    source: Option<&str>,
) -> Result<Vec<SearchCandidate>, String> {
    if matches!(category_ids, Some(ids) if ids.is_empty()) {
        return Ok(Vec::new());
    }
    let cat_sql = category_ids
        .map(|ids| {
            format!(
                " AND EXISTS (SELECT 1 FROM favorite_item_category ic WHERE ic.favorite_id=f.id AND ic.category_id IN ({}))",
                ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",")
            )
        })
        .unwrap_or_default();
    let sql = format!(
        "SELECT f.id, f.source, f.external_id, f.url, f.title, f.subtitle, f.description, f.status, \
         f.checked_at, f.ai_locked, f.ai_model, f.created_at, f.updated_at, f.favorited_at, f.is_starred, \
         COALESCE(substr(c.text, 1, {CONTENT_EXCERPT_CHARS}), '') \
         FROM favorite f LEFT JOIN favorite_content c ON c.favorite_id=f.id \
         WHERE f.status != 'gone' AND (?1 IS NULL OR f.source=?1){cat_sql} \
         ORDER BY COALESCE(f.favorited_at, f.created_at) DESC, f.id DESC LIMIT 50000"
    );
    db::with_conn(|conn| collect_candidates(conn, &sql, rusqlite::params![source]))
}

fn search_rows(
    keyword: &str,
    keywords: &[String],
    tag: Option<&str>,
    source: Option<&str>,
    limit: usize,
    max_groups: usize,
    allow_browse: bool,
) -> (Vec<FavoriteRow>, Vec<String>) {
    let plan = build_plan(keyword, keywords, max_groups);
    let (category_ids, tag_valid) = match tag.map(str::trim).filter(|s| !s.is_empty()) {
        Some(tag) => match resolve_category(tag)
            .and_then(|id| db::with_conn(|conn| db::descendant_ids(conn, id)).ok())
        {
            Some(ids) => (Some(ids), true),
            None => (Some(Vec::new()), false),
        },
        None => (None, true),
    };
    if !tag_valid {
        return (Vec::new(), plan.labels);
    }
    let candidates = match list_candidates(category_ids.as_deref(), source) {
        Ok(rows) => rows,
        Err(_) => return (Vec::new(), plan.labels),
    };
    if plan.groups.is_empty() {
        if !allow_browse {
            return (Vec::new(), plan.labels);
        }
        let rows = candidates.into_iter().take(limit).map(|c| c.row).collect();
        return (rows, plan.labels);
    }
    let mut scored: Vec<(usize, f32, FavoriteRow)> = candidates
        .iter()
        .filter_map(|candidate| {
            score_candidate(candidate, &plan)
                .map(|(count, score)| (count, score, candidate.row.clone()))
        })
        .collect();
    // 克隆 row 已在上面完成，按命中词组数优先、再加权分数、最后按新条目排序。
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.total_cmp(&a.1))
            .then(b.2.id.cmp(&a.2.id))
    });
    let rows = scored
        .into_iter()
        .take(limit)
        .map(|(_, _, row)| row)
        .collect();
    (rows, plan.labels)
}

fn format_rows(rows: &[FavoriteRow], header: &str) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let body = rows
        .iter()
        .map(|r| {
            let desc: String = r
                .description
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(DESC_CHAR_LIMIT)
                .collect();
            format!(
                "id={} | 《{}》 | 来源={} | 分类={} | 链接={} | 简介={}",
                r.id,
                r.title,
                r.source,
                if r.tags.is_empty() {
                    "未分类".into()
                } else {
                    r.tags.join("/")
                },
                r.url,
                desc
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!("{header}\n{body}");
    let mut out: String = text.chars().take(TOOL_RESULT_CHAR_LIMIT).collect();
    if text.chars().count() > TOOL_RESULT_CHAR_LIMIT {
        out.push_str("…（已截断）");
    }
    out
}

pub fn search_tool(args: &Value) -> String {
    let keyword = args.get("keyword").and_then(Value::as_str).unwrap_or("");
    let keywords: Vec<String> = args
        .get("keywords")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_LIMIT as u64)
        .clamp(1, MAX_LIMIT as u64) as usize;
    let tag = args.get("tag").and_then(Value::as_str);
    let source = args
        .get("source")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let allow_browse =
        keyword.trim().is_empty() && keywords.iter().all(|item| item.trim().is_empty());
    let (rows, labels) = search_rows(keyword, &keywords, tag, source, limit, 24, allow_browse);
    if rows.is_empty() {
        if labels.is_empty() {
            let tried = if keyword.trim().is_empty() {
                "空关键词"
            } else {
                keyword.trim()
            };
            return format!(
                "关键词「{tried}」没有命中收藏（请给更明确的核心名词，不会拿最近更新凑数）"
            );
        }
        return format!(
            "关键词「{}」没有命中收藏（已查标题/简介/URL/分类/正文并扩展离线中日英同义词；可换更短核心词或补分类，禁止拿最近更新凑数）",
            labels.join(" / ")
        );
    }
    format_rows(&rows, &format!("命中 {} 条：", rows.len()))
}

pub fn presearch(query: &str, limit: usize) -> String {
    let (rows, _) = search_rows(query, &[], None, None, limit, 16, false);
    format_rows(
        &rows,
        "本地多字段预检索候选（含离线中日英同义词扩展，供参考，可用工具核实或补搜）：",
    )
}
