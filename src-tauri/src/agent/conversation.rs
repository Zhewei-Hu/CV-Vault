//! 智能体回路编排：模型回复 → 工具执行 → 结果回传 → 继续或结束。
//! 页面不需要理解回路细节；运行策略、事件和后续推理扩展统一放在这里。

use super::client::chat_once;
use super::prompts::register::build_system_prompt;
use super::runtime::{AgentEvent, LoopPolicy};
use super::tools::{execute, tool_defs};
use super::{AIConfig, AgentTurnResult, AnchorEntries, ChatMessage};
use crate::db::{Db, Entry};
use crate::rag;

const RAG_LIMIT: usize = 5;

/// 默认入口保持现有调用稳定；需要定制步数或测试策略时使用下方显式入口。
pub async fn run_turn(
    config: &AIConfig,
    history: Vec<ChatMessage>,
    entries: &[Entry],
    user_id: &str,
    db: &Db,
) -> Result<AgentTurnResult, String> {
    run_turn_with_policy(config, history, entries, user_id, db, LoopPolicy::default()).await
}

/// 执行一轮对话，并返回结构化运行事件（不是模型私有思维链）。
pub async fn run_turn_with_policy(
    config: &AIConfig,
    mut history: Vec<ChatMessage>,
    entries: &[Entry],
    user_id: &str,
    db: &Db,
    policy: LoopPolicy,
) -> Result<AgentTurnResult, String> {
    let query = history
        .iter()
        .rev()
        .find(|message| message.role == "user")
        .and_then(|message| message.content.clone())
        .unwrap_or_default();
    let knowledge = rag::retrieve(db, &query, RAG_LIMIT);
    let profile = db.get_profile(user_id).unwrap_or_default();
    let skills = db.enabled_skills(user_id).unwrap_or_default();
    let system_prompt = build_system_prompt(entries, &knowledge, &profile, &skills);
    let tools = tool_defs();
    let mut entries_by_anchor: Vec<AnchorEntries> = Vec::new();
    let mut events = Vec::new();

    for step in 1..=policy.max_iterations.max(1) {
        events.push(AgentEvent::new(step, "model", "等待模型回复"));
        let reply = chat_once(config, &system_prompt, &history, &tools).await?;
        let calls = reply.tool_calls.clone().unwrap_or_default();

        if calls.is_empty() {
            let text = reply.content.clone().unwrap_or_default();
            history.push(ChatMessage {
                role: "assistant".to_string(),
                content: Some(text.clone()),
                tool_calls: None,
                tool_call_id: None,
            });
            events.push(AgentEvent::new(step, "completed", "对话已完成"));
            return Ok(AgentTurnResult {
                history,
                final_text: text,
                entries_by_anchor,
                events,
            });
        }

        history.push(ChatMessage {
            role: "assistant".to_string(),
            content: reply.content.clone(),
            tool_calls: reply.tool_calls.clone(),
            tool_call_id: None,
        });
        let anchor_index = history.len() - 1;
        let mut registered = Vec::new();
        for call in &calls {
            let result = execute(call, db, user_id);
            if let Some(entry) = result.entry {
                registered.push(entry);
            }
            events.push(AgentEvent::new(
                step,
                "tool",
                format!("{} 已执行", call.function.name),
            ));
            history.push(ChatMessage {
                role: "tool".to_string(),
                content: Some(result.result_text),
                tool_calls: None,
                tool_call_id: Some(call.id.clone()),
            });
        }
        if !registered.is_empty() {
            entries_by_anchor.push(AnchorEntries {
                anchor_index,
                entries: registered,
            });
        }
    }

    let final_text = "（回路达到迭代上限，请换个说法再试一次）".to_string();
    history.push(ChatMessage {
        role: "assistant".to_string(),
        content: Some(final_text.clone()),
        tool_calls: None,
        tool_call_id: None,
    });
    events.push(AgentEvent::new(
        policy.max_iterations.max(1),
        "iteration_limit",
        "已达到本轮工具调用上限",
    ));
    Ok(AgentTurnResult {
        history,
        final_text,
        entries_by_anchor,
        events,
    })
}
