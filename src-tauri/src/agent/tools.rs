//! 工具定义与执行器（function calling 核心）。
//! 工具 = 模型可调用的本地函数：模型输出 tool_calls，这里负责解析执行
//! 并把结果以 tool 消息回传。三个工具：
//! - register_entry：校验后直接把成果写入 SQLite，界面弹出可编辑资料卡
//! - update_entry：按 id 修改已入库条目（先读后合并，部分字段更新）
//! - delete_entry：按 id 删除已入库条目
//! 新增能力只需在 tool_defs 和 execute 中扩展。

use super::{EntryDraft, ToolCall};
use crate::db::{Db, Entry};
use crate::timeutil::now_iso;
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 条目字段的公共属性 Schema：register 必填三字段，update 全部可选
fn entry_props() -> serde_json::Value {
    serde_json::json!({
        "category": {
            "type": "string",
            "enum": ["course", "competition", "research", "project",
                     "volunteer", "certificate", "internship"]
        },
        "title": { "type": "string", "description": "成果标题，奖项等级写在这里" },
        "startDate": { "type": "string", "description": "开始时间，YYYY-MM-DD" },
        "endDate": { "type": "string", "description": "结束时间，YYYY-MM-DD，可省略" },
        "level": {
            "type": "string",
            "enum": ["校级", "省级", "国家级", "国际级"],
            "description": "级别，可省略"
        },
        "description": { "type": "string", "description": "一句话描述，可省略" },
        "tags": {
            "type": "array",
            "items": { "type": "string" },
            "description": "标签列表，可省略"
        },
        "extras": {
            "type": "object",
            "description": "弹性扩展字段：学业汇总可放 {weightedScore: 89.2, gpa: 3.8, ranking: \"前 8%\", strengths: [\"数据结构\"]}，来源可放 {source: \"email\"}；用户明确要求单科登记时才放 {score: 92, credit: 3}"
        }
    })
}

/// 向模型注册的全部工具（JSON Schema）。
pub fn tool_defs() -> Vec<serde_json::Value> {
    let mut update_props = entry_props();
    // update_entry 额外带一个必填的 id 字段
    update_props
        .as_object_mut()
        .expect("entry_props 必须是对象")
        .insert(
            "id".to_string(),
            serde_json::json!({
                "type": "string",
                "description": "目标条目的 id（来自用户档案注入）"
            }),
        );
    vec![
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "register_entry",
                "description": "把一条成果直接登记入库（立即生效，无需用户确认）。当收集到足够信息时调用；可以分多次调用登记多条。登记后界面会显示可编辑的资料卡。",
                "parameters": {
                    "type": "object",
                    "properties": entry_props(),
                    "required": ["category", "title", "startDate"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "update_entry",
                "description": "修改一条已入库的成果（用户要求改分数、改级别、补充描述等时使用）。id 为用户档案中对应条目的 id；只需传要修改的字段，其余保持不变。",
                "parameters": {
                    "type": "object",
                    "properties": update_props,
                    "required": ["id"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "delete_entry",
                "description": "删除一条已入库的成果（用户明确要求删除时使用）。删之前先在回复中向用户确认条目名称。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": {
                            "type": "string",
                            "description": "目标条目的 id（来自用户档案注入）"
                        }
                    },
                    "required": ["id"]
                }
            }
        }),
    ]
}

/// update_entry 的参数：id 必填，其余字段可选（只更新传入的字段）
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateArgs {
    id: String,
    category: Option<String>,
    title: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    level: Option<String>,
    description: Option<String>,
    tags: Option<Vec<String>>,
}

/// 工具执行结果：回传给模型的文本 + 可选的入库产物
pub struct ToolResult {
    /// 以 tool 消息回传给模型的结果文本（JSON，模型可读、前端可解析还原卡片）
    pub result_text: String,
    /// register_entry / update_entry 产生的真实条目（delete_entry 为 None）
    pub entry: Option<Entry>,
}

/// 参数校验（格式层）：类别枚举、日期格式、标题非空。
/// 校验失败的结果文本会回传给模型，引导它自我纠正后重新登记。
fn validate_draft(draft: &EntryDraft) -> Result<(), String> {
    const CATEGORIES: [&str; 7] = [
        "course",
        "competition",
        "research",
        "project",
        "volunteer",
        "certificate",
        "internship",
    ];
    if !CATEGORIES.contains(&draft.category.as_str()) {
        return Err(format!("category「{}」不在枚举内", draft.category));
    }
    if draft.title.trim().is_empty() {
        return Err("title 不能为空".to_string());
    }
    check_date(&draft.start_date, "startDate")?;
    if let Some(d) = &draft.end_date {
        check_date(d, "endDate")?;
    }
    Ok(())
}

/// 校验 YYYY-MM-DD 格式与真实日期范围（月份 1-12、天数 1-31）
fn check_date(date: &str, field: &str) -> Result<(), String> {
    let parts: Vec<&str> = date.split('-').collect();
    let err = || format!("{field}「{date}」不是合法的 YYYY-MM-DD 日期");
    if parts.len() != 3 {
        return Err(err());
    }
    let y: u32 = parts[0].parse().map_err(|_| err())?;
    let m: u32 = parts[1].parse().map_err(|_| err())?;
    let d: u32 = parts[2].parse().map_err(|_| err())?;
    if y < 1900 || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(err());
    }
    Ok(())
}

/// 生成条目主键：纳秒时间戳 + 原子计数器，本地单实例内唯一即可，
/// 不引入 uuid 依赖。
fn gen_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("{nanos:x}-{seq:x}")
}

/// 执行 register_entry：解析参数 → 校验 → 补齐 id / createdAt → 直接写入 SQLite。
/// 结果文本为入库条目的 JSON，前端凭它把资料卡绑定到真实记录。
fn exec_register(call: &ToolCall, db: &Db, user_id: &str) -> ToolResult {
    match serde_json::from_str::<EntryDraft>(&call.function.arguments) {
        Ok(draft) => match validate_draft(&draft) {
            Ok(()) => {
                let entry = Entry {
                    id: gen_id(),
                    category: draft.category,
                    title: draft.title.trim().to_string(),
                    start_date: draft.start_date,
                    end_date: draft.end_date.filter(|s| !s.is_empty()),
                    level: draft.level.filter(|s| !s.is_empty()),
                    description: draft.description.filter(|s| !s.is_empty()),
                    tags: draft.tags,
                    attachment_path: draft.attachment_path.filter(|s| !s.is_empty()),
                    extras: draft.extras.unwrap_or_else(|| serde_json::json!({})),
                    created_at: now_iso(),
                };
                match db.upsert(user_id, &entry) {
                    Ok(()) => ToolResult {
                        result_text: serde_json::json!({
                            "ok": true,
                            "message": "已直接登记入库，资料卡展示给用户，可在卡片上直接编辑或删除。",
                            "entry": entry,
                        })
                        .to_string(),
                        entry: Some(entry),
                    },
                    Err(e) => ToolResult {
                        result_text: format!("数据库写入失败：{e}。请检查参数后重新登记。"),
                        entry: None,
                    },
                }
            }
            Err(msg) => ToolResult {
                result_text: format!("登记校验失败：{msg}。请修正参数后重新调用 register_entry。"),
                entry: None,
            },
        },
        Err(_) => ToolResult {
            result_text: "登记参数解析失败，请重新生成合法参数。".to_string(),
            entry: None,
        },
    }
}

/// 执行 update_entry：先读出目标条目 → 合并传入字段 → 写回。
/// 只更新传入的字段，未传的保持不变；目标不存在时明确告知模型。
fn exec_update(call: &ToolCall, db: &Db, user_id: &str) -> ToolResult {
    let args: UpdateArgs = match serde_json::from_str(&call.function.arguments) {
        Ok(a) => a,
        Err(_) => {
            return ToolResult {
                result_text: "更新参数解析失败，请重新生成合法参数。".to_string(),
                entry: None,
            }
        }
    };
    let mut entry = match db.get(user_id, &args.id) {
        Ok(Some(e)) => e,
        Ok(None) => {
            return ToolResult {
                result_text: format!("找不到 id「{}」的条目，请核对档案中的 id。", args.id),
                entry: None,
            }
        }
        Err(e) => {
            return ToolResult {
                result_text: format!("读取失败：{e}"),
                entry: None,
            }
        }
    };
    // 合并：只覆盖传入的字段
    if let Some(c) = args.category {
        entry.category = c;
    }
    if let Some(t) = args.title {
        entry.title = t.trim().to_string();
    }
    if let Some(s) = args.start_date {
        entry.start_date = s;
    }
    if args.end_date.is_some() {
        entry.end_date = args.end_date.filter(|s| !s.is_empty());
    }
    if args.level.is_some() {
        entry.level = args.level.filter(|s| !s.is_empty());
    }
    if args.description.is_some() {
        entry.description = args.description.filter(|s| !s.is_empty());
    }
    if let Some(tags) = args.tags {
        entry.tags = tags;
    }
    // 更新后仍然过一遍关键字段校验，防止改出非法数据
    if entry.title.trim().is_empty() || check_date(&entry.start_date, "startDate").is_err() {
        return ToolResult {
            result_text: "更新后条目不合法（标题为空或日期非法），未保存。".to_string(),
            entry: None,
        };
    }
    match db.upsert(user_id, &entry) {
        Ok(()) => ToolResult {
            result_text: serde_json::json!({
                "ok": true,
                "message": "条目已更新。",
                "entry": entry,
            })
            .to_string(),
            entry: Some(entry),
        },
        Err(e) => ToolResult {
            result_text: format!("数据库写入失败：{e}"),
            entry: None,
        },
    }
}

/// 执行 delete_entry：确认目标存在后删除，回复中携带条目标题便于模型引用
fn exec_delete(call: &ToolCall, db: &Db, user_id: &str) -> ToolResult {
    let id = match serde_json::from_str::<serde_json::Value>(&call.function.arguments) {
        Ok(v) => v
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        Err(_) => {
            return ToolResult {
                result_text: "删除参数解析失败，请重新生成合法参数。".to_string(),
                entry: None,
            }
        }
    };
    let title = match db.get(user_id, &id) {
        Ok(Some(e)) => e.title,
        Ok(None) => {
            return ToolResult {
                result_text: format!("找不到 id「{id}」的条目，可能已被删除。"),
                entry: None,
            }
        }
        Err(e) => {
            return ToolResult {
                result_text: format!("读取失败：{e}"),
                entry: None,
            }
        }
    };
    match db.delete(user_id, &id) {
        Ok(()) => ToolResult {
            result_text: serde_json::json!({
                "ok": true,
                "message": format!("已删除「{title}」。"),
            })
            .to_string(),
            entry: None,
        },
        Err(e) => ToolResult {
            result_text: format!("删除失败：{e}"),
            entry: None,
        },
    }
}

/// 执行一次工具调用：按工具名分发到对应实现
pub fn execute(call: &ToolCall, db: &Db, user_id: &str) -> ToolResult {
    match call.function.name.as_str() {
        "register_entry" => exec_register(call, db, user_id),
        "update_entry" => exec_update(call, db, user_id),
        "delete_entry" => exec_delete(call, db, user_id),
        // 未注册的工具名：告知模型，避免它反复调用
        other => ToolResult {
            result_text: format!("未知工具：{other}"),
            entry: None,
        },
    }
}
