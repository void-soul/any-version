//! 思维导图的「概要 / 外框」分组标注：数据模型、持久化与 Tauri 命令。
//!
//! 概要（summary）挂在同一父级下的一组同级节点右侧，画一条括线 + 可编辑标签；
//! 外框（boundary）用圆角虚线框圈住所选节点自身（不含其子节点），可带文字说明。
//! 两者都只记录节点 id 列表，渲染位置由前端按节点当前坐标动态计算。

use super::db::{now_ts, sql, touch_document_inner, with_conn};
use serde::{Deserialize, Serialize};

fn default_group_color() -> String {
    "#34d399".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MindmapSummary {
    pub id: String,
    pub document_id: String,
    /// 概要覆盖的同级节点所属的父节点（根级同级为 null）
    #[serde(default)]
    pub parent_id: Option<String>,
    /// 被概要覆盖的节点 id（保持顺序）
    #[serde(default)]
    pub node_ids: Vec<String>,
    /// 概要标签文字（可为空）
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_group_color")]
    pub color: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MindmapBoundary {
    pub id: String,
    pub document_id: String,
    /// 外框圈住的节点 id（只含所选节点本身，不含其子节点）
    #[serde(default)]
    pub node_ids: Vec<String>,
    /// 外框文字说明（可为空）
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_group_color")]
    pub color: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertSummaryInput {
    pub document_id: String,
    pub summary: MindmapSummary,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSummaryInput {
    pub document_id: String,
    pub summary_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertBoundaryInput {
    pub document_id: String,
    pub boundary: MindmapBoundary,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteBoundaryInput {
    pub document_id: String,
    pub boundary_id: String,
}

/// 启动时幂等建表（在 db::build_connection 内调用）。
pub(super) fn ensure_schema(c: &rusqlite::Connection) -> Result<(), String> {
    c.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS mindmap_summaries (
            id TEXT PRIMARY KEY, document_id TEXT NOT NULL, parent_id TEXT,
            node_ids TEXT NOT NULL DEFAULT '[]', label TEXT NOT NULL DEFAULT '',
            color TEXT NOT NULL DEFAULT '#34d399', created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
            FOREIGN KEY(document_id) REFERENCES mindmap_documents(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_mm_summaries_doc ON mindmap_summaries(document_id);
        CREATE TABLE IF NOT EXISTS mindmap_boundaries (
            id TEXT PRIMARY KEY, document_id TEXT NOT NULL,
            node_ids TEXT NOT NULL DEFAULT '[]', label TEXT NOT NULL DEFAULT '',
            color TEXT NOT NULL DEFAULT '#34d399', created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
            FOREIGN KEY(document_id) REFERENCES mindmap_documents(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_mm_boundaries_doc ON mindmap_boundaries(document_id);
    "#,
    )
    .map_err(|e| format!("初始化概要/外框表失败: {}", e))?;
    Ok(())
}

fn parse_ids(raw: Option<String>) -> Vec<String> {
    raw.map(|s| serde_json::from_str(&s).unwrap_or_default())
        .unwrap_or_default()
}

fn row_to_summary(r: &rusqlite::Row) -> rusqlite::Result<MindmapSummary> {
    Ok(MindmapSummary {
        id: r.get(0)?,
        document_id: r.get(1)?,
        parent_id: r.get(2)?,
        node_ids: parse_ids(r.get(3)?),
        label: r.get(4)?,
        color: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn row_to_boundary(r: &rusqlite::Row) -> rusqlite::Result<MindmapBoundary> {
    Ok(MindmapBoundary {
        id: r.get(0)?,
        document_id: r.get(1)?,
        node_ids: parse_ids(r.get(2)?),
        label: r.get(3)?,
        color: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

pub(super) fn list_summaries_inner(
    c: &rusqlite::Connection,
    document_id: &str,
) -> Result<Vec<MindmapSummary>, String> {
    let mut s = c
        .prepare("SELECT id,document_id,parent_id,node_ids,label,color,created_at,updated_at FROM mindmap_summaries WHERE document_id=?1")
        .map_err(|e| e.to_string())?;
    let rows = s
        .query_map(rusqlite::params![document_id], row_to_summary)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub(super) fn list_boundaries_inner(
    c: &rusqlite::Connection,
    document_id: &str,
) -> Result<Vec<MindmapBoundary>, String> {
    let mut s = c
        .prepare("SELECT id,document_id,node_ids,label,color,created_at,updated_at FROM mindmap_boundaries WHERE document_id=?1")
        .map_err(|e| e.to_string())?;
    let rows = s
        .query_map(rusqlite::params![document_id], row_to_boundary)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn upsert_summary_inner(c: &rusqlite::Connection, s: &MindmapSummary) -> Result<(), String> {
    if s.node_ids.is_empty() {
        return Err("概要至少需要包含一个节点".into());
    }
    let ts = now_ts();
    let ids = serde_json::to_string(&s.node_ids).map_err(|e| e.to_string())?;
    let exists: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM mindmap_summaries WHERE id=?1",
            rusqlite::params![s.id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists > 0 {
        sql(c.execute(
            "UPDATE mindmap_summaries SET parent_id=?1,node_ids=?2,label=?3,color=?4,updated_at=?5 WHERE id=?6",
            rusqlite::params![s.parent_id, ids, s.label, s.color, ts, s.id],
        ))?;
    } else {
        sql(c.execute(
            "INSERT INTO mindmap_summaries (id,document_id,parent_id,node_ids,label,color,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
            rusqlite::params![s.id, s.document_id, s.parent_id, ids, s.label, s.color, ts],
        ))?;
    }
    touch_document_inner(c, &s.document_id)?;
    Ok(())
}

fn upsert_boundary_inner(c: &rusqlite::Connection, b: &MindmapBoundary) -> Result<(), String> {
    if b.node_ids.is_empty() {
        return Err("外框至少需要包含一个节点".into());
    }
    let ts = now_ts();
    let ids = serde_json::to_string(&b.node_ids).map_err(|e| e.to_string())?;
    let exists: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM mindmap_boundaries WHERE id=?1",
            rusqlite::params![b.id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists > 0 {
        sql(c.execute(
            "UPDATE mindmap_boundaries SET node_ids=?1,label=?2,color=?3,updated_at=?4 WHERE id=?5",
            rusqlite::params![ids, b.label, b.color, ts, b.id],
        ))?;
    } else {
        sql(c.execute(
            "INSERT INTO mindmap_boundaries (id,document_id,node_ids,label,color,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
            rusqlite::params![b.id, b.document_id, ids, b.label, b.color, ts],
        ))?;
    }
    touch_document_inner(c, &b.document_id)?;
    Ok(())
}

pub(super) fn detach_deleted_nodes(
    c: &rusqlite::Connection,
    document_id: &str,
    removed: &[String],
) -> Result<(), String> {
    if removed.is_empty() {
        return Ok(());
    }
    let removed: std::collections::HashSet<&str> = removed.iter().map(|s| s.as_str()).collect();
    let ts = now_ts();
    // 概要
    let summaries: Vec<(String, Vec<String>)> = {
        let mut s = c
            .prepare("SELECT id,node_ids FROM mindmap_summaries WHERE document_id=?1")
            .map_err(|e| e.to_string())?;
        let rows = s
            .query_map(rusqlite::params![document_id], |r| {
                Ok((r.get::<_, String>(0)?, parse_ids(r.get(1)?)))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };
    for (id, ids) in summaries {
        if !ids.iter().any(|x| removed.contains(x.as_str())) {
            continue;
        }
        let kept: Vec<String> = ids
            .into_iter()
            .filter(|x| !removed.contains(x.as_str()))
            .collect();
        if kept.is_empty() {
            sql(c.execute(
                "DELETE FROM mindmap_summaries WHERE id=?1",
                rusqlite::params![id],
            ))?;
        } else {
            let json = serde_json::to_string(&kept).map_err(|e| e.to_string())?;
            sql(c.execute(
                "UPDATE mindmap_summaries SET node_ids=?1,updated_at=?2 WHERE id=?3",
                rusqlite::params![json, ts, id],
            ))?;
        }
    }
    // 外框
    let boundaries: Vec<(String, Vec<String>)> = {
        let mut s = c
            .prepare("SELECT id,node_ids FROM mindmap_boundaries WHERE document_id=?1")
            .map_err(|e| e.to_string())?;
        let rows = s
            .query_map(rusqlite::params![document_id], |r| {
                Ok((r.get::<_, String>(0)?, parse_ids(r.get(1)?)))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };
    for (id, ids) in boundaries {
        if !ids.iter().any(|x| removed.contains(x.as_str())) {
            continue;
        }
        let kept: Vec<String> = ids
            .into_iter()
            .filter(|x| !removed.contains(x.as_str()))
            .collect();
        if kept.is_empty() {
            sql(c.execute(
                "DELETE FROM mindmap_boundaries WHERE id=?1",
                rusqlite::params![id],
            ))?;
        } else {
            let json = serde_json::to_string(&kept).map_err(|e| e.to_string())?;
            sql(c.execute(
                "UPDATE mindmap_boundaries SET node_ids=?1,updated_at=?2 WHERE id=?3",
                rusqlite::params![json, ts, id],
            ))?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn mm_upsert_summary(input: UpsertSummaryInput) -> Result<(), String> {
    with_conn(|c| upsert_summary_inner(c, &input.summary))
}

#[tauri::command]
pub fn mm_delete_summary(input: DeleteSummaryInput) -> Result<(), String> {
    with_conn(|c| {
        sql(c.execute(
            "DELETE FROM mindmap_summaries WHERE id=?1",
            rusqlite::params![input.summary_id],
        ))?;
        touch_document_inner(c, &input.document_id)?;
        Ok(())
    })
}

#[tauri::command]
pub fn mm_upsert_boundary(input: UpsertBoundaryInput) -> Result<(), String> {
    with_conn(|c| upsert_boundary_inner(c, &input.boundary))
}

#[tauri::command]
pub fn mm_delete_boundary(input: DeleteBoundaryInput) -> Result<(), String> {
    with_conn(|c| {
        sql(c.execute(
            "DELETE FROM mindmap_boundaries WHERE id=?1",
            rusqlite::params![input.boundary_id],
        ))?;
        touch_document_inner(c, &input.document_id)?;
        Ok(())
    })
}
