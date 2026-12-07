//! 单次模型调用：与 OpenAI 兼容接口的一次 chat completion 往返。
//! 工具执行回路的编排逻辑在 conversation.rs，本模块只负责单次调用。

use super::{AIConfig, AgentReply, ChatMessage, ToolCall};
use serde::Deserialize;
use serde::Serialize;

/// 请求体：messages + 工具列表 + 温度
#[derive(Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
    /// 工具列表：function 工具 + 可选的智谱 web_search
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<serde_json::Value>,
}

/// 响应体：只取 choices[0].message 的 content / tool_calls
#[derive(Deserialize)]
struct ChatResponse {
    choices: Option<Vec<Choice>>,
}

#[derive(Deserialize)]
struct Choice {
    message: Option<ResponseMessage>,
}

#[derive(Deserialize)]
struct ResponseMessage {
    content: Option<String>,
    tool_calls: Option<Vec<ToolCall>>,
}

/// 调用大模型聊天接口，返回结构化回复（文本 + 可选工具调用）。
/// 每次调用无状态：完整历史（含工具消息）由 conversation.rs 维护并整体发送。
pub async fn chat_once(
    config: &AIConfig,
    system_prompt: &str,
    history: &[ChatMessage],
    function_tools: &[serde_json::Value],
) -> Result<AgentReply, String> {
    if config.api_key.trim().is_empty() {
        return Err("请先配置 API Key（界面填写或 ai.config.json 配置文件）".to_string());
    }

    // 组装消息：系统提示词 + 历史对话（含工具调用与工具结果）
    let mut messages = Vec::with_capacity(history.len() + 1);
    messages.push(ChatMessage {
        role: "system".to_string(),
        content: Some(system_prompt.to_string()),
        tool_calls: None,
        tool_call_id: None,
    });
    messages.extend_from_slice(history);

    // 工具列表 = function 工具 + 可选智谱服务端联网搜索
    let mut tools = function_tools.to_vec();
    if config.enable_web_search {
        tools.push(serde_json::json!({
            "type": "web_search",
            "web_search": { "enable": true }
        }));
    }

    let request = ChatRequest {
        model: config.model.clone(),
        messages,
        temperature: 0.3, // 结构化任务，低随机性更稳定
        tools,
    };

    let url = format!("{}/chat/completions", config.base_url);
    let resp = reqwest::Client::new()
        .post(&url)
        .header("Authorization", format!("Bearer {}", config.api_key))
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("网络请求失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!(
            "接口返回 {status}：{}",
            &text[..text.len().min(200)]
        ));
    }

    let data: ChatResponse = resp
        .json()
        .await
        .map_err(|e| format!("响应解析失败: {e}"))?;

    let message = data
        .choices
        .and_then(|c| c.into_iter().next())
        .and_then(|c| c.message)
        .ok_or_else(|| "接口返回为空".to_string())?;

    Ok(AgentReply {
        content: message.content,
        tool_calls: message.tool_calls,
    })
}
