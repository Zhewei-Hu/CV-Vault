//! 智能体（Agent）后端核心：AI 登记助手的「大脑」。
//!
//! 模块划分与前端界面层呼应：
//! - client.rs       单次模型调用（HTTP，OpenAI 完整消息格式）
//! - tools.rs        function calling 工具定义与执行器
//! - prompts/        提示词工程，按通道拆分：register.rs（登记对话）+
//!                   polish.rs（简历润色），Skill 注入在 register.rs
//! - conversation.rs 智能体回路（agent loop）：工具调用 → 执行 → 回传 → 再调用
//!
//! 前端只负责界面与会话持久化；所有智能体逻辑都在此后端运行。
//! API Key 由本机直接发往模型服务商，不经过任何中间服务器。

pub mod client;
pub mod conversation;
pub mod materials;
pub mod polish;
pub mod prompts;
pub mod resume;
pub mod runtime;
pub mod tools;

use serde::{Deserialize, Serialize};

use crate::db::Entry;

/// AI 接口配置：三段式（OpenAI 兼容）+ 可选温度 + 联网搜索开关
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AIConfig {
    /// 例：https://open.bigmodel.cn/api/paas/v4
    pub base_url: String,
    pub api_key: String,
    /// 例：glm-4-flash
    pub model: String,
    /// 可选采样温度；None 时请求不携带该字段，由模型服务商使用默认值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// 是否启用智谱服务端联网搜索（web_search 工具）。
    /// 启用后模型可自动检索实时信息（如比赛报名日期），
    /// 每次检索约多消耗 1000 tokens。
    #[serde(default)]
    pub enable_web_search: bool,
}

/// 一次函数调用（OpenAI tool_calls 格式）
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: FunctionCall,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FunctionCall {
    pub name: String,
    /// JSON 字符串形式的参数（OpenAI 规范）
    pub arguments: String,
}

/// 聊天消息（OpenAI 完整格式）。
/// assistant 消息可能只含 tool_calls 而无 content；
/// tool 角色消息携带 tool_call_id 回传工具执行结果。
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ChatMessage {
    pub role: String,
    /// 工具调用型 assistant 消息 content 为 null，故用 Option
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

/// 模型单次回复载体：文本与工具调用并存
#[derive(Debug, Serialize)]
pub struct AgentReply {
    pub content: Option<String>,
    pub tool_calls: Option<Vec<ToolCall>>,
}

/// AI 工具的登记输入（id / createdAt 由后端在入库前生成）
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EntryDraft {
    pub category: String,
    pub title: String,
    pub start_date: String,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub attachment_path: Option<String>,
    /// 弹性扩展字段（JSON）：不确定结构的数据（成绩表明细 / 邮件摘要等）
    #[serde(default)]
    pub extras: Option<serde_json::Value>,
}

/// 一轮对话的完整产物：更新后的完整历史 + 已入库条目锚点
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTurnResult {
    /// 回传完整历史（含追加的 assistant / tool 消息），前端直接替换本地副本
    pub history: Vec<ChatMessage>,
    /// 模型最终的可见回复文本
    pub final_text: String,
    /// 条目锚点：发起 tool_calls 的 assistant 消息索引 → 本轮直接入库的条目
    pub entries_by_anchor: Vec<AnchorEntries>,
    /// 可观察运行事件；未来规划 / 反思模块沿用这一出口，不改前端调用方式。
    pub events: Vec<runtime::AgentEvent>,
}

/// 锚点：某条 assistant 消息触发的入库条目列表。
/// 条目已是数据库里的真实记录（含 id），界面上的卡片直接绑定它们，
/// 编辑即保存、不需要二次确认。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorEntries {
    pub anchor_index: usize,
    pub entries: Vec<Entry>,
}
