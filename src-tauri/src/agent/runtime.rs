//! 智能体运行策略与可观察事件。
//!
//! 这里只记录步骤、工具名和结果状态，不保存或展示模型私有推理文本。
//! 后续规划、反思、推理摘要等能力可作为新 stage 接入，不必改动页面组件。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy)]
pub struct LoopPolicy {
    /// 单轮最大模型调用次数，包含工具执行后的续写。
    pub max_iterations: usize,
}

impl Default for LoopPolicy {
    fn default() -> Self {
        Self { max_iterations: 5 }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AgentEvent {
    /// 从 1 开始的回路步数。
    pub step: usize,
    /// model / tool / completed / iteration_limit；后续可扩展 planning / reflection。
    pub stage: String,
    /// 工具名或完成状态，不包含敏感参数与隐藏思维链。
    pub summary: String,
}

impl AgentEvent {
    pub fn new(step: usize, stage: impl Into<String>, summary: impl Into<String>) -> Self {
        Self {
            step,
            stage: stage.into(),
            summary: summary.into(),
        }
    }
}
