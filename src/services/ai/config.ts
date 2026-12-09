// 智能体配置：三段式接口配置（OpenAI 兼容）+ 可选温度 + 联网搜索开关。
//
// 安全说明：API Key 优先从当前账号的 users/<user_id>/ai.config.json 读取
//（CVVAULT_AI_CONFIG 可提供部署级公共兜底配置），
// 与代码、工具完全分离；请求由本机直接发往模型服务商，不经过任何中间服务器。
// 配置文件没有的字段才用界面配置（localStorage）兜底，且界面保存时
// 不会把文件里的 key 写进 localStorage。

/** AI 接口配置 */
import { accountStorageKey } from "../accountScope";

export interface AIConfig {
  baseUrl: string;
  apiKey: string;
  model: string;
  /** 可选采样温度；留空则不发送 temperature，由模型服务商使用默认值 */
  temperature?: number;
  /** 启用智谱服务端联网搜索（web_search 工具），可查询比赛日期等实时信息 */
  enableWebSearch: boolean;
}

/** 后端配置文件 ai.config.json 的结构（字段全部可选） */
export interface AIConfigFile {
  apiKey?: string;
  baseUrl?: string;
  model?: string;
  temperature?: number;
  enableWebSearch?: boolean;
}

/** 配置在 localStorage 中的存储 key（仅存界面可调的非敏感字段） */
const CONFIG_KEY = "cvvault-ai-config";

/** 默认配置：智谱 GLM 免费档模型，配置好 key 即可用 */
export const DEFAULT_CONFIG: AIConfig = {
  baseUrl: "https://open.bigmodel.cn/api/paas/v4",
  apiKey: "",
  model: "glm-4-flash",
  enableWebSearch: true
};

export function loadAIConfig(): AIConfig {
  const raw = localStorage.getItem(accountStorageKey(CONFIG_KEY));
  if (!raw) return { ...DEFAULT_CONFIG };
  try {
    return { ...DEFAULT_CONFIG, ...(JSON.parse(raw) as Partial<AIConfig>) };
  } catch {
    return { ...DEFAULT_CONFIG };
  }
}

/** 保存界面配置；key 来自配置文件时不落盘（保持配置文件为唯一来源） */
export function saveAIConfig(config: AIConfig, apiKeyFromFile = false): void {
  if (apiKeyFromFile) {
    const { apiKey: _, ...rest } = config;
    localStorage.setItem(accountStorageKey(CONFIG_KEY), JSON.stringify(rest));
    return;
  }
  localStorage.setItem(accountStorageKey(CONFIG_KEY), JSON.stringify(config));
}

/**
 * 解析最终生效配置 = 界面配置 兜底 + 配置文件覆盖（文件优先）。
 * apiKeyFromFile 标记 key 来源：true 时界面只读展示，不保存到 localStorage。
 */
export function mergeConfig(
  ui: AIConfig,
  file: AIConfigFile | null
): { config: AIConfig; apiKeyFromFile: boolean } {
  if (!file) return { config: { ...ui }, apiKeyFromFile: false };
  const apiKey = file.apiKey?.trim() ? file.apiKey.trim() : ui.apiKey;
  return {
    config: {
      baseUrl: file.baseUrl?.trim() || ui.baseUrl,
      apiKey,
      model: file.model?.trim() || ui.model,
      temperature: file.temperature ?? ui.temperature,
      enableWebSearch: file.enableWebSearch ?? ui.enableWebSearch
    },
    apiKeyFromFile: Boolean(file.apiKey?.trim())
  };
}
