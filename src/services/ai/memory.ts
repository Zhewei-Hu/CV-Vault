// 会话持久化：聊天消息存 localStorage，切换标签页 / 重启应用后对话不丢失。
import type { ChatMessage } from "./types";
import { accountStorageKey } from "../accountScope";

/** 会话在 localStorage 中的存储 key */
const CHAT_KEY = "cvvault-ai-chat";

/** 持久化的消息数量上限：控制 localStorage 体积，保留最近 100 条 */
const CHAT_LIMIT = 100;

export function saveChatMessages(messages: ChatMessage[]): void {
  localStorage.setItem(accountStorageKey(CHAT_KEY), JSON.stringify(messages.slice(-CHAT_LIMIT)));
}

export function loadChatMessages(): ChatMessage[] {
  const raw = localStorage.getItem(accountStorageKey(CHAT_KEY));
  if (!raw) return [];
  try {
    return JSON.parse(raw) as ChatMessage[];
  } catch {
    return [];
  }
}

/** 清空会话（保留开场白由组件重新注入） */
export function clearChatMessages(): void {
  localStorage.removeItem(accountStorageKey(CHAT_KEY));
}

/** 把旧格式（```json 代码块）的草稿文本替换为占位文本。
 * 当前版本走 function calling 不再产生 JSON 块，
 * 此函数仅用于兼容显示早期会话里残留的代码块。 */
export function stripDraftBlocks(content: string): string {
  return (
    content.replace(/```json[\s\S]*?```/g, "").trim() ||
    "（已生成资料卡，见下方）"
  );
}
