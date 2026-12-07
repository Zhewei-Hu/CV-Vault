// 智能体类型：与 Rust 后端 src-tauri/src/agent/mod.rs 中的结构一一对应。
// 智能体逻辑全部在后端运行，这里只是前后端共享的数据契约。
import type { Entry } from "../../types";

/** 一次函数调用（OpenAI tool_calls 格式） */
export interface ToolCall {
  id: string;
  type: string;
  function: {
    name: string;
    /** JSON 字符串形式的参数（OpenAI 规范） */
    arguments: string;
  };
}

/** 聊天消息（OpenAI 完整格式）。
 * assistant 消息可能只含 tool_calls 而无 content；
 * tool 角色消息携带 tool_call_id 回传工具执行结果。 */
export interface ChatMessage {
  role: "system" | "user" | "assistant" | "tool";
  content: string | null;
  tool_calls?: ToolCall[];
  tool_call_id?: string;
}

/** 条目锚点：发起 tool_calls 的 assistant 消息索引 → 本轮直接入库的条目。
 * 条目是数据库里的真实记录（含 id），卡片编辑即保存、删除即移除。 */
export interface AnchorEntries {
  anchorIndex: number;
  entries: Entry[];
}

export interface AgentEvent {
  step: number;
  stage: "model" | "tool" | "completed" | "iteration_limit" | string;
  summary: string;
}

/** 后端 ai_turn 命令返回的一轮对话产物 */
export interface AgentTurnResult {
  /** 更新后的完整历史（含追加的 assistant / tool 消息） */
  history: ChatMessage[];
  /** 模型最终的可见回复文本 */
  finalText: string;
  entriesByAnchor: AnchorEntries[];
  /** 结构化运行事件；不包含模型私有推理文本 */
  events: AgentEvent[];
}
