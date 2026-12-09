// 智能体模块公开出口：聚合导出各子模块，组件只需从这里导入。
// 注意：智能体逻辑（提示词 / 工具 / 回路 / RAG）已迁移到 Rust 后端
// （src-tauri/src/agent/ + src-tauri/src/rag.rs），本目录只保留界面辅助模块。
export { DEFAULT_CONFIG, loadAIConfig, saveAIConfig, mergeConfig } from "./config";
export type { AIConfig, AIConfigFile } from "./config";
export { runAgentTurn, polishEntries, generateResume, generateMaterials } from "./turn";
export type { AgentTurnResult, ChatMessage } from "./types";
export type { GeneratedResume, MaterialsResult, PolishedItem, ResumeLanguage } from "./turn";
export {
  clearChatMessages,
  loadChatMessages,
  saveChatMessages,
  stripDraftBlocks
} from "./memory";
