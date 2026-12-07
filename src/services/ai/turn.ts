// 智能体调用入口：桌面走 Tauri 命令，网页 / 手机走 cv-vault-server 的
// REST 接口。智能体回路（RAG 检索 → 工具调用 → 入库）完整运行在 Rust 侧，
// 前端只负责把历史和档案传入、把结果渲染出来。
import { invoke } from "@tauri-apps/api/core";
import { backendMode, getAIConfigFile } from "../data";
import type { Entry, Profile } from "../../types";
import { profileToMap } from "../../types";
import { mergeConfig, type AIConfig } from "./config";
import type { AgentTurnResult, ChatMessage } from "./types";

/** 所有 AI 通道共用后端配置，避免登记有密钥而简历 / 材料读取为空。 */
async function effectiveConfig(uiConfig: AIConfig): Promise<AIConfig> {
  return mergeConfig(uiConfig, await getAIConfigFile()).config;
}

/** AI 润色产物：某条条目的简历语言描述（与后端 PolishedItem 对应） */
export interface PolishedItem {
  id: string;
  description: string;
}

/**
 * 执行一轮对话：历史就地追加消息后整体回传，前端直接替换本地副本。
 * 需要桌面模式或服务端模式（智能体运行在 Rust 后端）。
 */
export async function runAgentTurn(
  uiConfig: AIConfig,
  history: ChatMessage[],
  entries: Entry[]
): Promise<AgentTurnResult> {
  const config = await effectiveConfig(uiConfig);
  const mode = await backendMode();
  if (mode === "tauri") {
    return invoke<AgentTurnResult>("ai_turn", { config, history, entries });
  }
  if (mode === "server") {
    const res = await fetch("/api/ai_turn", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ config, history, entries })
    });
    if (!res.ok) {
      throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
    }
    return (await res.json()) as AgentTurnResult;
  }
  throw new Error("AI 助手需要桌面模式或服务端模式：智能体运行在 Rust 后端");
}

/**
 * AI 简历润色：把选中条目的描述改写成简历语言。
 * 返回 id → 润色后描述 的映射；不写数据库，只影响渲染。
 */
export async function polishEntries(
  uiConfig: AIConfig,
  entries: Entry[]
): Promise<Map<string, string>> {
  const config = await effectiveConfig(uiConfig);
  const mode = await backendMode();
  let items: PolishedItem[];
  if (mode === "tauri") {
    items = await invoke<PolishedItem[]>("ai_polish", { config, entries });
  } else if (mode === "server") {
    const res = await fetch("/api/ai_polish", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ config, entries })
    });
    if (!res.ok) {
      throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
    }
    items = (await res.json()) as PolishedItem[];
  } else {
    throw new Error("AI 润色需要桌面模式或服务端模式");
  }
  return new Map(items.map((i) => [i.id, i.description]));
}

/** AI 简历生成产物：完整简历 HTML（__PHOTO__ 为照片占位符） */
export interface GeneratedResume {
  html: string;
}

/**
 * AI 简历生成：把模板 XML 作为设计范例交给模型学习，
 * 由模型直接输出完整带样式的 HTML。证件照以 __PHOTO__ 占位，
 * 前端替换为真实 data URI 后预览 / 下载。
 */
export async function generateResume(
  uiConfig: AIConfig,
  profile: Profile,
  entries: Entry[],
  templateXml: string,
  hasPhoto: boolean,
  instructions?: string
): Promise<string> {
  const config = await effectiveConfig(uiConfig);
  const mode = await backendMode();
  let result: GeneratedResume;
  if (mode === "tauri") {
    result = await invoke<GeneratedResume>("ai_generate_resume", {
      config,
      entries,
      profile: profileToMap(profile),
      templateXml,
      hasPhoto,
      instructions: instructions ?? null
    });
  } else if (mode === "server") {
    const res = await fetch("/api/ai_resume", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        config,
        entries,
        profile: profileToMap(profile),
        templateXml,
        hasPhoto,
        instructions: instructions ?? null
      })
    });
    if (!res.ok) {
      throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
    }
    result = (await res.json()) as GeneratedResume;
  } else {
    throw new Error("AI 生成简历需要桌面模式或服务端模式");
  }
  return result.html;
}

export interface MaterialItem {
  name: string;
  entryId: string | null;
  status: "ready" | "missing";
  fileName: string | null;
  note: string;
}

/** 申请书、逐项材料状态和真实 ZIP；档案与附件由后端直接读取。 */
export interface MaterialsResult {
  application: string;
  materials: MaterialItem[];
  missing: string[];
  packageName: string;
  packageData: number[];
}

export async function generateMaterials(
  uiConfig: AIConfig,
  noticeText: string
): Promise<MaterialsResult> {
  const config = await effectiveConfig(uiConfig);
  const mode = await backendMode();
  if (mode === "tauri") {
    return invoke<MaterialsResult>("ai_generate_materials", { config, noticeText });
  }
  if (mode === "server") {
    const res = await fetch("/api/ai_materials", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ config, noticeText })
    });
    if (!res.ok) throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
    return (await res.json()) as MaterialsResult;
  }
  throw new Error("材料整理需要桌面模式或服务端模式");
}
