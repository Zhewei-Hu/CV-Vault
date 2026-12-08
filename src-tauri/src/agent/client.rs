//! 单次模型调用：与 OpenAI 兼容接口的一次 chat completion 往返。
//! 工具执行回路的编排逻辑在 conversation.rs，本模块只负责单次调用。

use super::{AIConfig, AgentReply, ChatMessage, ToolCall};
use serde::Deserialize;
use serde::Serialize;
use std::time::Duration;

/// 单次模型请求的连接与总等待上限，避免前端无限停留在加载状态。
const AI_REQUEST_TIMEOUT_SECS: u64 = 5 * 60;

fn request_error(error: reqwest::Error, context: &str) -> String {
    if error.is_timeout() {
        format!(
            "AI 接口连接或响应超过 {} 分钟，已停止等待。请检查网络与模型服务状态后重试。",
            AI_REQUEST_TIMEOUT_SECS / 60
        )
    } else {
        format!("{context}: {error}")
    }
}

/// 请求体：messages + 可选温度 + 工具列表
#[derive(Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<serde_json::Value>,
    /// 未配置时不发送 temperature，避免覆盖模型服务商的默认值或特殊约束。
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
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

/// 文本与视觉通道共用网络、工具和错误处理。
async fn send_messages(
    config: &AIConfig,
    messages: Vec<serde_json::Value>,
    function_tools: &[serde_json::Value],
) -> Result<AgentReply, String> {
    if config.api_key.trim().is_empty() {
        return Err("请先配置 API Key（界面填写或 ai.config.json 配置文件）".to_string());
    }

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
        temperature: config.temperature,
        tools,
    };

    let url = format!("{}/chat/completions", config.base_url);
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(AI_REQUEST_TIMEOUT_SECS))
        .timeout(Duration::from_secs(AI_REQUEST_TIMEOUT_SECS))
        .build()
        .map_err(|e| format!("创建 AI 请求客户端失败: {e}"))?;
    let resp = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", config.api_key))
        .json(&request)
        .send()
        .await
        .map_err(|e| request_error(e, "网络请求失败"))?;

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
        .map_err(|e| request_error(e, "响应读取或解析失败"))?;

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

/// 普通文本通道：完整历史由 conversation.rs 维护并整体发送。
pub async fn chat_once(
    config: &AIConfig,
    system_prompt: &str,
    history: &[ChatMessage],
    function_tools: &[serde_json::Value],
) -> Result<AgentReply, String> {
    let mut chat_messages = Vec::with_capacity(history.len() + 1);
    chat_messages.push(ChatMessage {
        role: "system".to_string(),
        content: Some(system_prompt.to_string()),
        tool_calls: None,
        tool_call_id: None,
    });
    chat_messages.extend_from_slice(history);
    let messages = chat_messages
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("序列化聊天消息失败: {e}"))?;
    send_messages(config, messages, function_tools).await
}

/// 用户参考模板专用视觉通道，不影响其他 Agent 的文本消息结构。
pub async fn chat_once_with_images(
    config: &AIConfig,
    system_prompt: &str,
    user_prompt: &str,
    images: &[String],
) -> Result<AgentReply, String> {
    if images.is_empty() || images.len() > 3 {
        return Err("参考模板需要 1～3 张页面图".to_string());
    }
    let mut content = vec![serde_json::json!({ "type": "text", "text": user_prompt })];
    for image in images {
        if !image.starts_with("data:image/") {
            return Err("参考页面图格式无效".to_string());
        }
        content.push(serde_json::json!({
            "type": "image_url",
            "image_url": { "url": image }
        }));
    }
    let messages = vec![
        serde_json::json!({ "role": "system", "content": system_prompt }),
        serde_json::json!({ "role": "user", "content": content }),
    ];
    send_messages(config, messages, &[]).await
}

#[cfg(test)]
mod tests {
    use super::ChatRequest;

    fn request_with_temperature(temperature: Option<f32>) -> ChatRequest {
        ChatRequest {
            model: "demo-model".into(),
            messages: Vec::new(),
            temperature,
            tools: Vec::new(),
        }
    }

    #[test]
    fn omitted_temperature_is_not_serialized() {
        let value = serde_json::to_value(request_with_temperature(None)).unwrap();
        assert!(value.get("temperature").is_none());
    }

    #[test]
    fn configured_temperature_is_serialized() {
        let value = serde_json::to_value(request_with_temperature(Some(1.0))).unwrap();
        assert_eq!(value.get("temperature").and_then(|v| v.as_f64()), Some(1.0));
    }
}
