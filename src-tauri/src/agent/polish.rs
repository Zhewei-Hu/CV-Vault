//! 简历润色通道：把选中的成果条目交给模型，把描述改写成简历语言。
//! 与对话回路独立：一次性请求（不走工具循环），返回 id → 润色后描述 的映射。
//! 润色结果只影响简历渲染，不改写数据库，用户可放心使用。

use super::client::chat_once;
use super::prompts::polish::POLISH_PROMPT;
use super::{AIConfig, ChatMessage};
use crate::db::Entry;
use serde::{Deserialize, Serialize};

/// 润色产物：某条条目的简历语言描述
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishedItem {
    pub id: String,
    pub description: String,
}

/// 执行一次润色：条目序列化后交给模型，解析返回的 JSON 数组。
/// 解析失败（模型没按格式输出）返回空列表而不是报错，界面静默降级。
pub async fn polish(config: &AIConfig, entries: &[Entry]) -> Result<Vec<PolishedItem>, String> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let payload = serde_json::to_string(entries).map_err(|e| e.to_string())?;
    let history = vec![ChatMessage {
        role: "user".to_string(),
        content: Some(format!("请润色以下成果条目：\n{payload}")),
        tool_calls: None,
        tool_call_id: None,
    }];
    // 润色不需要联网搜索与工具，直接纯文本请求
    let reply = chat_once(config, POLISH_PROMPT, &history, &[]).await?;
    let text = reply.content.unwrap_or_default();
    Ok(parse_items(&text))
}

/// 从模型回复中提取 JSON 数组并解析。
/// 模型可能包在 ```json 代码块里或带前后缀文字，取第一个 [ 到最后一个 ]。
fn parse_items(text: &str) -> Vec<PolishedItem> {
    let start = match text.find('[') {
        Some(i) => i,
        None => return Vec::new(),
    };
    let end = match text.rfind(']') {
        Some(i) if i > start => i,
        _ => return Vec::new(),
    };
    serde_json::from_str(&text[start..=end]).unwrap_or_default()
}
