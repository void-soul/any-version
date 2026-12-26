//! 收藏搜索 Agent：用户用自然语言提需求，Agent 在本地收藏库里检索并整理成清单。
//!
//! 与安装助手同一套写法（抄 EchoBird 的 agent 形态、收敛到 Kira 已有的能力）：
//! - 只给三个只读动作（检索 / 看正文 / 看统计），**绝不写库**——收藏是用户的心血，
//!   agent 手滑一下就找不回来了；
//! - 模型可自由选择（前端选供应商 + 模型，后端只做回退）；
//! - 输出要求整理成整齐的清单（分组 + 一句话推荐理由 + 链接），而不是把原始记录倒出来。

use serde_json::json;
use tauri::Emitter;

use super::db;
use crate::commands::ai::channel::{complete_chat_messages, CompleteOutcome, NoHooks};
use crate::commands::ai::config::load_ai_config;
use crate::commands::ai::models::AiProvider;

/// Agent 可用的工具（OpenAI function calling 格式）。
pub const FAV_AGENT_TOOLS: &str = r##"[
  { "type": "function", "function": { "name": "search_favorites", "description": "检索本地收藏库（本地多字段关键词 + 离线中日英同义词，匹配标题、简介、链接、分类和已缓存正文，无需向量服务）。跨语言需求可在 keywords 同时给中文、英文、日文核心名词以进一步提高召回。只有用户明确问「最近收藏/刚存的」时才让关键词留空浏览最近收藏。", "parameters": { "type": "object", "properties": { "keyword": { "type": "string", "description": "核心关键词（可选）" }, "keywords": { "type": "array", "items": { "type": "string" }, "description": "多语言核心词数组（建议同时给中/英/日词，如 [\"爬虫\",\"web scraping\",\"スクレイピング\"]），最多 8~12 个（可选）" }, "tag": { "type": "string", "description": "只在该分类下找（可选，分类名或「父/子」路径）" }, "source": { "type": "string", "description": "只在该来源找：github / bilibili / zhihu（可选）" }, "limit": { "type": "integer", "description": "最多返回几条，默认 10，最多 20" } } } } },
  { "type": "function", "function": { "name": "get_favorite_content", "description": "读取某条收藏缓存下来的正文（README 等），用于确认它到底讲什么、值不值得推荐。正文可能很长，只返回前若干字符。", "parameters": { "type": "object", "properties": { "id": { "type": "integer", "description": "收藏条目的 id（来自 search_favorites 的结果）" } }, "required": ["id"] } } },
  { "type": "function", "function": { "name": "list_favorite_tags", "description": "列出收藏库里的分类及各分类条数，用于判断从哪个分类入手。", "parameters": { "type": "object", "properties": {} , "required": [] } } }
]"##;

/// 事件名：前端订阅后渲染「检索到 N 条 / 读了某条正文 / 完成」。
pub const FAV_AGENT_EVENT: &str = "favorites-agent-progress";

/// 单条正文最多给模型看多少字符（README 动辄几万字符，会把上下文撑爆）。
const CONTENT_CHAR_LIMIT: usize = 1500;
/// 单次检索结果最多给模型看多少字符（超了就截断）。
const TOOL_RESULT_CHAR_LIMIT: usize = 3000;
/// 整个会话累计的检索结果字符预算：超了就把**最早**的检索结果压成「id + 标题」，
/// 否则第 6 轮还在重发第 1 轮的 10 条完整记录（每轮都重发，token 是二次增长的）。
const CONTEXT_CHAR_BUDGET: usize = 12_000;
/// 分类列表最多给多少行（分类多的库整棵树倒出来又是一大坨）。
const MAX_TAG_LINES: usize = 40;

/// 一次检索会话的记账状态（跨轮次）。
#[derive(Default)]
struct FavAgentState {
    /// 每条 tool 结果在 `messages` 里的下标与字符数，用于超预算时折叠最旧的
    results: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavAgentStep {
    /// "reasoning"（真实思考内容） | "toolCall" | "toolResult" | "done"
    pub step: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavAgentReply {
    /// 整理好的结果（Markdown）
    pub text: String,
    pub steps: Vec<FavAgentStep>,
}

fn emit(app: &tauri::AppHandle, step: &FavAgentStep) {
    let _ = app.emit(FAV_AGENT_EVENT, step.clone());
}

/// 上下文超预算时，把**最早**的 tool 结果压成一行（保留 id + 标题即可）。
///
/// 每轮都会重发完整历史，越到后面越贵；折叠最旧的那些（模型通常已经消化过）
/// 能砍掉大部分重复体积，又不丢已检索到的候选。
fn compact_context(messages: &mut Vec<serde_json::Value>, state: &mut FavAgentState) {
    let total: usize = state.results.iter().map(|(_, len)| *len).sum();
    let mut budget = total;
    if budget <= CONTEXT_CHAR_BUDGET {
        return;
    }
    for (idx, len) in state.results.iter_mut() {
        if budget <= CONTEXT_CHAR_BUDGET {
            break;
        }
        let Some(msg) = messages.get_mut(*idx) else {
            continue;
        };
        let Some(content) = msg.get("content").and_then(|v| v.as_str()) else {
            continue;
        };
        // 折叠：只留前 200 字符（够看到「命中 N 条」和前几条标题）
        let head: String = content.chars().take(200).collect();
        let condensed = format!("{head}…（较早的结果已折叠，需要明细请用原关键词重新检索）");
        *msg = json!({ "role": "tool", "tool_call_id": msg.get("tool_call_id").cloned().unwrap_or(serde_json::Value::Null), "content": condensed });
        let new_len = condensed.chars().count();
        budget = budget.saturating_sub(*len) + new_len;
        *len = new_len;
    }
}

fn system_prompt() -> String {
    "你是 Kira 的「收藏检索助手」。用户会用自然语言说出他想要找的东西，你在他本机收藏库\
     （GitHub star / B站收藏 / 知乎收藏）里检索，并把结果整理成整齐的清单。\
     系统已先做一轮本地多字段与同义词预检索，候选附在本提示下方，可直接核实使用。\n\n\
     【工作方式】\
     1. 跨语言需求（例如中文搜英文/日文链接）在 search_favorites 的 keywords 数组里同时给中文、英文、日文核心名词；\
     2. 预检索候选不足时换 1~2 组更短的核心词补搜，或调 list_favorite_tags 按分类收敛；\
     3. 对拿不准的条目用 get_favorite_content 看正文确认（最多看 2~3 条，省 token）；\
     4. 马上给出整理好的结果，别为了凑条目反复检索。\n\n\
     【输出格式（必须）】\
     用 Markdown：\
     - 开头一句「共找到 N 条相关收藏」（N 必须与下面列出的条数一致）；\
     - 按主题分 1~4 组，每组一个三级标题（只有 1 组时可省略分组标题）；\
     - 每条一行：`- [标题](链接) —— 一句话说明为什么符合需求`；\
     - 有真实相关结果时，末尾用一行「其中《X》最贴合你的需求，因为……」给出首选建议。\n\n\
     【硬规则】\
     - 只推荐检索结果里真实存在的条目：严禁编造标题或链接。\
     - 只有用户明确问「最近收藏 / 刚存了什么」时才允许关键词留空浏览最近收藏；**禁止拿最近更新冒充相关结果**。\
     - 检索不到就直说没找到，并说明试过哪些语言的关键词，不要凑数。\
     - 全程用中文，简洁，不写客套话。\n"
        .to_string()
}

fn pick_provider_model(
    provider_id: Option<&str>,
    model_id: Option<&str>,
) -> Result<(AiProvider, String), String> {
    let config = load_ai_config();
    let provider = provider_id
        .and_then(|pid| config.providers.iter().find(|p| p.id == pid))
        .or_else(|| {
            config
                .providers
                .iter()
                .find(|p| !p.api_key.trim().is_empty())
        })
        .ok_or_else(|| "还没有配置可用的供应商（请先在 AI 模块「模型」页添加一个）".to_string())?
        .clone();
    let model = model_id
        .filter(|m| !m.trim().is_empty())
        .map(|m| m.to_string())
        .or_else(|| provider.active_model_id.clone())
        .or_else(|| provider.models.first().map(|m| m.id.clone()))
        .ok_or_else(|| format!("供应商「{}」下没有可用模型", provider.name))?;
    Ok((provider, model))
}

/// 收藏检索 Agent 入口：跑一轮「思考 + 检索」循环，返回整理好的结果。
#[tauri::command]
pub async fn fav_agent_search(
    app: tauri::AppHandle,
    provider_id: Option<String>,
    model_id: Option<String>,
    prompt: String,
) -> Result<FavAgentReply, String> {
    crate::runtime_tasks::run_if_enabled("favorites", async move {
        let text = prompt.trim();
        if text.is_empty() {
            return Err("请先说出你想找什么".to_string());
        }
        let (provider, model) = pick_provider_model(provider_id.as_deref(), model_id.as_deref())?;
        // 轮数来自模块设置（与思维导图「Agent 轮数」同一口径），不再硬编码
        let max_rounds = super::settings::load_settings().agent_rounds;

        let presearch = super::search::presearch(text, 25);
        let mut system_content = system_prompt();
        let mut steps: Vec<FavAgentStep> = Vec::new();
        if !presearch.is_empty() {
            system_content.push_str("\n\n");
            system_content.push_str(&presearch);
            let step = FavAgentStep {
                step: "toolResult".to_string(),
                text: presearch,
                tool: Some("search_favorites".to_string()),
            };
            steps.push(step.clone());
            emit(&app, &step);
        }
        let mut messages: Vec<serde_json::Value> = vec![
            json!({ "role": "system", "content": system_content }),
            json!({ "role": "user", "content": text }),
        ];
        let mut state = FavAgentState::default();

        for _round in 0..max_rounds {
            let outcome: CompleteOutcome = complete_chat_messages(
                &NoHooks,
                &provider,
                &model,
                &messages,
                0.3,
                Some(FAV_AGENT_TOOLS),
                // 记账下沉到通道：tool_id 必传，收藏检索的消耗自动进 AI 模块用量面板
                crate::commands::ai::usage::tool_ids::FAVORITES,
            )
            .await?;

            // 这一轮的真实思考内容。以前这里发的是硬编码的「检索中…」——
            // 那既不透明也没有信息量，用户看到的是我们自己编的一句话，
            // 而不是模型到底在想什么（`CompleteOutcome.reasoning` 一直有值，只是没往外发）。
            if let Some(reasoning) = outcome
                .reasoning
                .as_deref()
                .filter(|r| !r.trim().is_empty())
            {
                let thought = FavAgentStep {
                    step: "reasoning".to_string(),
                    text: reasoning.trim().to_string(),
                    tool: None,
                };
                steps.push(thought.clone());
                emit(&app, &thought);
            }

            let tool_calls = outcome
                .message
                .as_ref()
                .and_then(|m| m.get("tool_calls"))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if tool_calls.is_empty() {
                let answer = if outcome.text.trim().is_empty() {
                    "没能整理出结果，请换个说法再试一次。".to_string()
                } else {
                    outcome.text.clone()
                };
                let done = FavAgentStep {
                    step: "done".to_string(),
                    text: answer.clone(),
                    tool: None,
                };
                steps.push(done.clone());
                emit(&app, &done);
                return Ok(FavAgentReply {
                    text: answer,
                    steps,
                });
            }

            if let Some(message) = outcome.message.clone() {
                messages.push(message);
            }
            for call in tool_calls {
                let id = call
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let name = call
                    .get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let args_raw = call
                    .get("function")
                    .and_then(|f| f.get("arguments"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("{}");
                let args: serde_json::Value = serde_json::from_str(args_raw).unwrap_or(json!({}));

                let call_step = FavAgentStep {
                    step: "toolCall".to_string(),
                    text: name.clone(),
                    tool: Some(name.clone()),
                };
                steps.push(call_step.clone());
                emit(&app, &call_step);

                let result = run_tool(&name, &args);
                let result_step = FavAgentStep {
                    step: "toolResult".to_string(),
                    text: result.clone(),
                    tool: Some(name.clone()),
                };
                steps.push(result_step.clone());
                emit(&app, &result_step);

                state.results.push((messages.len(), result.chars().count()));
                messages.push(json!({ "role": "tool", "tool_call_id": id, "content": result }));
            }
            // 每轮结束压一次上下文：超预算就把最早的检索结果折叠成一行，
            // 否则后面每一轮都要重发前面所有完整结果（token 二次增长）。
            compact_context(&mut messages, &mut state);
        }

        messages
            .push(json!({ "role": "user", "content": "请直接给出整理好的结果（不要再检索）。" }));
        let final_outcome = complete_chat_messages(
            &NoHooks,
            &provider,
            &model,
            &messages,
            0.3,
            None,
            crate::commands::ai::usage::tool_ids::FAVORITES,
        )
        .await?;
        let answer = if final_outcome.text.trim().is_empty() {
            "检索步数用完了还没整理好，请缩小需求范围再试。".to_string()
        } else {
            final_outcome.text.clone()
        };
        let done = FavAgentStep {
            step: "done".to_string(),
            text: answer.clone(),
            tool: None,
        };
        steps.push(done.clone());
        emit(&app, &done);
        Ok(FavAgentReply {
            text: answer,
            steps,
        })
    })
    .await
}

/// 把查询拆成多个检索词：「Rust 爬虫」这种传单个子串必然 0 命中（SQL 是 `LIKE '%词%'`）。
/// 分隔符覆盖空格、中英文标点。
pub fn split_terms(keyword: &str) -> Vec<String> {
    keyword
        .split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '、' | '，'
                        | ','
                        | '。'
                        | '.'
                        | '；'
                        | ';'
                        | '／'
                        | '/'
                        | '｜'
                        | '|'
                        | '+'
                        | '＋'
                )
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .take(4) // 再多就是噪音，也浪费往返
        .collect()
}

/// 截断到指定字符数（中文按字符切，避免切出半个 UTF-8）。
fn truncate_chars(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    let mut out: String = chars[..limit].iter().collect();
    out.push_str("…（已截断）");
    out
}

/// 执行一个检索动作（全部只读）。
fn run_tool(name: &str, args: &serde_json::Value) -> String {
    match name {
        "search_favorites" => super::search::search_tool(args),
        "get_favorite_content" => {
            let Some(id) = args.get("id").and_then(|v| v.as_i64()) else {
                return "缺少 id".to_string();
            };
            match db::with_conn(|conn| db::get_content(conn, id)) {
                Ok(Some(content)) => {
                    let body: String = content.text.chars().take(CONTENT_CHAR_LIMIT).collect();
                    if body.is_empty() {
                        "这条没有缓存正文（可先在列表里打开一次让它缓存）".to_string()
                    } else {
                        format!("正文（前 {} 字）：{}", CONTENT_CHAR_LIMIT, body)
                    }
                }
                Ok(None) => "这条没有缓存正文（可先在列表里打开一次让它缓存）".to_string(),
                Err(e) => format!("读取失败：{}", e),
            }
        }
        "list_favorite_tags" => match db::with_conn(|conn| db::stats(conn)) {
            Ok(stats) => {
                if stats.categories.is_empty() {
                    "收藏库里还没有任何分类".to_string()
                } else {
                    // 分类是多级的：给模型看「父/子」路径，它才知道该拿哪一层去筛
                    fn walk(nodes: &[db::CategoryNode], prefix: &str, out: &mut Vec<String>) {
                        for n in nodes {
                            let path = if prefix.is_empty() {
                                n.name.clone()
                            } else {
                                format!("{}/{}", prefix, n.name)
                            };
                            out.push(format!(
                                "{}（本层 {} 条 / 含子级 {} 条）",
                                path, n.count, n.total
                            ));
                            walk(&n.children, &path, out);
                        }
                    }
                    let mut lines = Vec::new();
                    walk(&stats.categories, "", &mut lines);
                    // 分类多的库整棵树倒出来很占上下文：只给前 N 行
                    let omitted = lines.len().saturating_sub(MAX_TAG_LINES);
                    let mut out = lines
                        .into_iter()
                        .take(MAX_TAG_LINES)
                        .collect::<Vec<_>>()
                        .join("\n");
                    if omitted > 0 {
                        out.push_str(&format!("\n（还有 {} 个分类未列出）", omitted));
                    }
                    truncate_chars(&out, TOOL_RESULT_CHAR_LIMIT)
                }
            }
            Err(e) => format!("读取分类失败：{}", e),
        },
        other => format!(
            "未知工具 {}（只能用 search_favorites / get_favorite_content / list_favorite_tags）",
            other
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 多词查询必须能拆开：SQL 是 `LIKE '%词%'`，「Rust 爬虫」整串传进去必然 0 命中。
    #[test]
    fn split_terms_breaks_multi_word_queries() {
        assert_eq!(split_terms("Rust 爬虫"), vec!["Rust", "爬虫"]);
        assert_eq!(split_terms("爬虫、反爬"), vec!["爬虫", "反爬"]);
        assert_eq!(split_terms("  "), Vec::<String>::new());
        // 词太多只取前 4 个（再多就是噪音 + 多一次往返）
        assert_eq!(split_terms("a b c d e f").len(), 4);
    }

    /// 截断按字符切，中文不能切出半个 UTF-8（否则序列化到 JSON 会变成非法字符）。
    #[test]
    fn truncate_chars_respects_char_boundaries() {
        assert_eq!(truncate_chars("短", 10), "短");
        let long: String = "中文".repeat(100);
        let cut = truncate_chars(&long, 10);
        assert!(cut.starts_with("中文中文中文中文中文"));
        assert!(cut.ends_with("…（已截断）"));
        // 必须是合法 UTF-8（char 切分保证）
        assert_eq!(cut.chars().count(), 10 + 6);
    }

    /// 上下文超预算时折叠最旧的结果，且**保留 tool_call_id**
    /// （丢了它 OpenAI 协议会直接报「tool_call_id 对应不上」）。
    #[test]
    fn compact_context_folds_oldest_results_and_keeps_tool_call_id() {
        let mut state = FavAgentState::default();
        let mut messages: Vec<serde_json::Value> = vec![];
        // 5 条 4000 字符的结果 → 远超 12000 预算
        for i in 0..5 {
            let big = "x".repeat(4000);
            state.results.push((messages.len(), big.chars().count()));
            messages
                .push(json!({ "role": "tool", "tool_call_id": format!("c{i}"), "content": big }));
        }
        compact_context(&mut messages, &mut state);

        let total: usize = state.results.iter().map(|(_, l)| *l).sum();
        assert!(total <= CONTEXT_CHAR_BUDGET, "折叠后应回到预算内: {total}");
        // 折叠过的消息仍带 tool_call_id 与 role
        for (idx, _) in &state.results {
            assert_eq!(messages[*idx]["role"], "tool");
            assert!(
                messages[*idx]["tool_call_id"].as_str().is_some(),
                "tool_call_id 不能丢: {}",
                messages[*idx]
            );
        }
        // 最新的那条不该被折叠（模型还要用它整理结果）
        let last = state.results.last().unwrap().0;
        assert!(messages[last]["content"]
            .as_str()
            .unwrap()
            .contains("xxxxxx"));
    }

    /// 预算内时什么都不动（幂等，避免每轮无谓地重写消息）。
    #[test]
    fn compact_context_is_noop_within_budget() {
        let mut state = FavAgentState::default();
        let mut messages: Vec<serde_json::Value> =
            vec![json!({ "role": "tool", "tool_call_id": "c0", "content": "很短" })];
        state.results.push((0, 3));
        compact_context(&mut messages, &mut state);
        assert_eq!(messages[0]["content"], "很短");
    }

    /// Agent 轮数来自设置且被钳制（与思维导图「Agent 轮数」同一口径，不再硬编码 8）。
    #[test]
    fn agent_rounds_setting_defaults_and_clamps() {
        use super::super::settings::{
            clamp_agent_rounds, DEFAULT_AGENT_ROUNDS, MAX_AGENT_ROUNDS, MIN_AGENT_ROUNDS,
        };
        assert_eq!(DEFAULT_AGENT_ROUNDS, 6);
        assert_eq!(clamp_agent_rounds(0), MIN_AGENT_ROUNDS);
        assert_eq!(clamp_agent_rounds(999), MAX_AGENT_ROUNDS);
        assert_eq!(clamp_agent_rounds(4), 4);
        // 旧设置文件没有该字段时回默认（serde default）
        let parsed: super::super::settings::FavoriteSettings =
            serde_json::from_str(r#"{"leftWidth":300}"#).unwrap();
        assert_eq!(parsed.agent_rounds, DEFAULT_AGENT_ROUNDS);
    }

    /// 工具集里 keyword 不再是必填（留空 = 浏览兜底），且仍是合法 JSON。
    #[test]
    fn tools_spec_makes_keyword_optional_and_stays_valid_json() {
        let spec: serde_json::Value =
            serde_json::from_str(FAV_AGENT_TOOLS).expect("工具集必须是合法 JSON");
        let arr = spec.as_array().unwrap();
        let search = arr
            .iter()
            .find(|t| t["function"]["name"] == "search_favorites")
            .expect("应有 search_favorites");
        let required = search["function"]["parameters"]["required"].as_array();
        assert!(
            required.map(|r| r.is_empty()).unwrap_or(true),
            "keyword 不该是必填（留空才能浏览兜底）"
        );
    }
}
