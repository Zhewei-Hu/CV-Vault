// 数据服务层：前端与持久化之间的唯一通道。
//
// 三种运行环境，暴露同一组异步接口，上层组件无需感知差异：
// - 桌面（Tauri）：invoke 调 Rust 命令，数据存本机 SQLite；
// - 服务端模式（网页 / 手机）：fetch 调 cv-vault-server 的 REST 接口，
//   数据存服务端的 SQLite，AI 智能体也在服务端运行；
// - 纯浏览器降级：localStorage mock，仅用于界面预览（无 AI 能力）。
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { AuthSession, AuthUser, Entry, Profile, Skill } from "../types";
import { EMPTY_PROFILE, newEntryId, profileFromMap, profileToMap } from "../types";
import type { AIConfigFile } from "./ai/config";
import { mockCurrentUser, mockLogin, mockLogout, mockRegister } from "./mockAuth";

/** 是否运行在 Tauri 桌面环境（Webview 会注入 __TAURI_INTERNALS__） */
const inTauri =
  typeof (window as unknown as { __TAURI_INTERNALS__?: unknown })
    .__TAURI_INTERNALS__ !== "undefined";

export const isDesktop = inTauri;

/** 后端模式：tauri（桌面命令）/ server（HTTP 服务端）/ mock（浏览器降级） */
export type BackendMode = "tauri" | "server" | "mock";

/** 模式探测缓存：/api/health 只探测一次，避免每个请求都握手 */
let cachedMode: BackendMode | null = null;

/** 探测当前后端模式；服务端不在线时自动降级为 mock */
export async function backendMode(): Promise<BackendMode> {
  if (inTauri) return "tauri";
  if (cachedMode) return cachedMode;
  try {
    const res = await fetch("/api/health", { signal: AbortSignal.timeout(1500) });
    cachedMode = res.ok ? "server" : "mock";
  } catch {
    cachedMode = "mock";
  }
  return cachedMode;
}

/** 服务端模式下的统一请求封装：非 2xx 抛出后端错误文本 */
async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`/api${path}`, init);
  if (!res.ok) {
    throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
  }
  return (await res.json()) as T;
}

/** POST JSON 的便捷封装 */
function postJson<T>(path: string, body: unknown): Promise<T> {
  return request<T>(path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body)
  });
}

// ---------- 本地账号与登录会话（三模式同一接口） ----------

const AUTH_TOKEN_KEY = "cvvault-auth-token";

export function loadAuthToken(): string {
  return localStorage.getItem(AUTH_TOKEN_KEY) ?? "";
}

export function storeAuthSession(session: AuthSession): void {
  localStorage.setItem(AUTH_TOKEN_KEY, session.token);
}

export function clearAuthToken(): void {
  localStorage.removeItem(AUTH_TOKEN_KEY);
}

/** 注册并自动登录；桌面与服务端由 Rust 处理，纯浏览器走本地预览实现。 */
export async function registerAccount(
  name: string,
  email: string,
  password: string
): Promise<AuthSession> {
  if (inTauri) return invoke<AuthSession>("register_user", { name, email, password });
  if ((await backendMode()) === "server") {
    return postJson<AuthSession>("/auth/register", { name, email, password });
  }
  return mockRegister(name, email, password);
}

export async function loginAccount(email: string, password: string): Promise<AuthSession> {
  if (inTauri) return invoke<AuthSession>("login_user", { email, password });
  if ((await backendMode()) === "server") {
    return postJson<AuthSession>("/auth/login", { email, password });
  }
  return mockLogin(email, password);
}

export async function logoutAccount(token: string): Promise<void> {
  if (inTauri) return invoke("logout_user", { token });
  if ((await backendMode()) === "server") {
    await postJson<null>("/auth/logout", { token });
    return;
  }
  mockLogout(token);
}

/** 启动时恢复登录；无效 token 返回 null，绝不直接信任 localStorage。 */
export async function currentAccount(token: string): Promise<AuthUser | null> {
  if (inTauri) return invoke<AuthUser | null>("current_user", { token });
  if ((await backendMode()) === "server") {
    return postJson<AuthUser | null>("/auth/me", { token });
  }
  return mockCurrentUser(token);
}

/** 浏览器降级存储的 localStorage key */
const STORAGE_KEY = "cvvault-entries";

/** 浏览器环境的示例数据：让首次打开界面时就能看到完整效果 */
const seedEntries: Entry[] = [
  {
    id: newEntryId(),
    category: "course",
    title: "本科成绩单｜加权平均分 89.2",
    startDate: "2026-06-30",
    description: "GPA 3.8 / 4.0，专业排名前 8%",
    tags: ["学业汇总"],
    extras: { weightedScore: 89.2, gpa: 3.8, ranking: "前 8%" },
    createdAt: "2026-07-01T10:00:00.000Z"
  },
  {
    id: newEntryId(),
    category: "competition",
    title: "全国大学生数学建模竞赛 省级一等奖",
    startDate: "2025-09-15",
    level: "省级",
    description: "负责模型构建与论文撰写",
    tags: ["数学建模"],
    createdAt: "2025-09-16T10:00:00.000Z"
  },
  {
    id: newEntryId(),
    category: "research",
    title: "大学生创新创业训练计划（国家级立项）",
    startDate: "2025-03-01",
    endDate: "2026-04-30",
    level: "国家级",
    description: "基于图神经网络的校园活动推荐系统",
    tags: ["科研"],
    createdAt: "2025-03-02T10:00:00.000Z"
  },
  {
    id: newEntryId(),
    category: "certificate",
    title: "CET-6 成绩单（532 分）",
    startDate: "2024-12-15",
    description: "大学英语六级考试",
    tags: ["英语", "证书"],
    createdAt: "2024-12-16T10:00:00.000Z"
  },
  {
    id: newEntryId(),
    category: "internship",
    title: "某互联网公司后端开发实习",
    startDate: "2025-07-01",
    endDate: "2025-09-30",
    description: "参与订单系统重构，负责缓存层设计",
    tags: ["实习", "后端"],
    createdAt: "2025-10-01T10:00:00.000Z"
  }
];

// ---------- 浏览器降级实现（localStorage） ----------

function loadMock(): Entry[] {
  const raw = localStorage.getItem(STORAGE_KEY);
  if (raw) {
    try {
      return JSON.parse(raw) as Entry[];
    } catch {
      return [];
    }
  }
  // 仅纯浏览器预览使用示例；真实 SQLite 首次启动始终为空
  localStorage.setItem(STORAGE_KEY, JSON.stringify(seedEntries));
  return seedEntries;
}

function saveMock(entries: Entry[]): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(entries));
}

/** 浏览器预览同样完整替换成果与个人信息；不模拟真实附件恢复。 */
function importMock(json: string): ImportSummary {
  const backup = JSON.parse(json) as {
    entries?: Entry[];
    profile?: Profile;
    attachments?: unknown[];
  };
  const incoming = backup.entries ?? [];
  saveMock(incoming);
  if (backup.profile) {
    localStorage.setItem(PROFILE_KEY, JSON.stringify(backup.profile));
  } else {
    localStorage.removeItem(PROFILE_KEY);
  }
  return {
    entries: incoming.length,
    attachments: 0,
    missingAttachments: backup.attachments?.length ?? 0,
    profileImported: Boolean(backup.profile)
  };
}

// ---------- 对外统一接口 ----------

/** 查询全部成果（时间线数据源） */
export async function listEntries(): Promise<Entry[]> {
  if (inTauri) return invoke<Entry[]>("list_entries");
  if ((await backendMode()) === "server") return request<Entry[]>("/entries");
  return loadMock();
}

export async function createEntry(entry: Entry): Promise<void> {
  if (inTauri) return invoke("create_entry", { entry });
  if ((await backendMode()) === "server") {
    await postJson("/entries", entry);
    return;
  }
  const all = loadMock();
  all.push(entry);
  saveMock(all);
}

export async function updateEntry(entry: Entry): Promise<void> {
  if (inTauri) return invoke("update_entry", { entry });
  if ((await backendMode()) === "server") {
    await request(`/entries/${entry.id}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(entry)
    });
    return;
  }
  const all = loadMock();
  const idx = all.findIndex((e) => e.id === entry.id);
  if (idx >= 0) all[idx] = entry;
  saveMock(all);
}

export async function deleteEntry(id: string): Promise<void> {
  if (inTauri) return invoke("delete_entry", { id });
  if ((await backendMode()) === "server") {
    await request(`/entries/${id}`, { method: "DELETE" });
    return;
  }
  saveMock(loadMock().filter((e) => e.id !== id));
}

/** 导出全量备份（JSON 字符串），前端负责落盘或下载 */
export async function exportBackup(): Promise<string> {
  if (inTauri) {
    return invoke<string>("export_backup", {
      exportedAt: new Date().toISOString()
    });
  }
  if ((await backendMode()) === "server") {
    const res = await fetch("/api/backup");
    if (!res.ok) throw new Error(`服务端错误（${res.status}）`);
    return res.text();
  }
  return JSON.stringify(
    {
      app: "cv-vault",
      version: 1,
      exportedAt: new Date().toISOString(),
      entries: loadMock()
    },
    null,
    2
  );
}

export interface ImportSummary {
  entries: number;
  attachments: number;
  missingAttachments: number;
  profileImported: boolean;
}

/** 完整覆盖为备份中的成果、个人信息和附件；兼容 v1 备份。 */
export async function importBackup(json: string): Promise<ImportSummary> {
  if (inTauri) return invoke<ImportSummary>("import_backup", { json });
  if ((await backendMode()) === "server") {
    const res = await fetch("/api/backup", { method: "POST", body: json });
    if (!res.ok) throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
    return (await res.json()) as ImportSummary;
  }
  return importMock(json);
}

/** 上传证明材料：字节数组送入后端落盘（桌面或服务端），返回绝对路径。
 * 证明材料一般只是扫描件 / PDF，限 8MB。 */
const ATTACHMENT_MAX_BYTES = 8 * 1024 * 1024;

export async function uploadAttachment(file: File): Promise<string> {
  if (file.size > ATTACHMENT_MAX_BYTES) {
    throw new Error("文件超过 8MB，请先压缩或转存后再试");
  }
  const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
  if (inTauri) {
    return invoke<string>("save_attachment", { fileName: file.name, data: bytes });
  }
  if ((await backendMode()) === "server") {
    return postJson<string>("/attachments", { fileName: file.name, data: bytes });
  }
  throw new Error("上传证明文件需要桌面模式或服务端模式");
}

// ---------- 个人信息档案（三模式同一接口） ----------

const PROFILE_KEY = "cvvault-profile";

export async function loadProfile(): Promise<Profile> {
  if (inTauri) {
    return profileFromMap(await invoke<Record<string, string>>("get_profile"));
  }
  if ((await backendMode()) === "server") {
    return profileFromMap(await request<Record<string, string>>("/profile"));
  }
  const raw = localStorage.getItem(PROFILE_KEY);
  if (!raw) return { ...EMPTY_PROFILE };
  try {
    return { ...EMPTY_PROFILE, ...(JSON.parse(raw) as Profile) };
  } catch {
    return { ...EMPTY_PROFILE };
  }
}

export async function saveProfile(profile: Profile): Promise<void> {
  if (inTauri) return invoke("set_profile", { profile: profileToMap(profile) });
  if ((await backendMode()) === "server") {
    await request("/profile", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(profileToMap(profile))
    });
    return;
  }
  localStorage.setItem(PROFILE_KEY, JSON.stringify(profile));
}

// ---------- AI 接口配置文件（ai.config.json） ----------

/** 读取后端 AI 配置文件；无配置文件或纯浏览器模式返回 null */
export async function getAIConfigFile(): Promise<AIConfigFile | null> {
  if (inTauri) {
    return invoke<AIConfigFile | null>("get_ai_config");
  }
  if ((await backendMode()) === "server") {
    return request<AIConfigFile | null>("/ai_config");
  }
  return null;
}

/** 保存设置页的 AI 配置；真实后端写入 ai.config.json，浏览器预览只解析。 */
export async function saveAIConfigFile(json: string): Promise<AIConfigFile> {
  if (inTauri) return invoke<AIConfigFile>("save_ai_config", { json });
  if ((await backendMode()) === "server") {
    const res = await fetch("/api/ai_config", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: json
    });
    if (!res.ok) throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
    return (await res.json()) as AIConfigFile;
  }
  return JSON.parse(json) as AIConfigFile;
}

// ---------- AI 技能（Skill）管理 ----------

const SKILLS_KEY = "cvvault-skills";

/** 浏览器降级模式读取技能列表 */
function loadMockSkills(): Skill[] {
  const raw = localStorage.getItem(SKILLS_KEY);
  if (!raw) return [];
  try {
    return JSON.parse(raw) as Skill[];
  } catch {
    return [];
  }
}

/** 浏览器降级模式保存技能列表 */
function saveMockSkills(skills: Skill[]): void {
  localStorage.setItem(SKILLS_KEY, JSON.stringify(skills));
}

/** 列出全部技能（含禁用的，管理界面用） */
export async function listSkills(): Promise<Skill[]> {
  if (inTauri) return invoke<Skill[]>("list_skills");
  if ((await backendMode()) === "server") return request<Skill[]>("/skills");
  return loadMockSkills();
}

/** 导入 Skill 文件（JSON 字符串），返回技能名 */
export async function importSkill(json: string): Promise<string> {
  if (inTauri) return invoke<string>("import_skill", { json });
  if ((await backendMode()) === "server") {
    const res = await fetch("/api/skills", { method: "POST", body: json });
    if (!res.ok) throw new Error(`服务端错误（${res.status}）：${await res.text()}`);
    return (await res.json()) as string;
  }
  // 降级模式：直接解析存 localStorage（知识条目仅服务端可用，忽略）
  const parsed = JSON.parse(json) as {
    name?: string;
    description?: string;
    prompt?: string;
    enabled?: boolean;
  };
  if (!parsed.name || !parsed.prompt) throw new Error("Skill 缺少 name 或 prompt 字段");
  const skills = loadMockSkills();
  const skill: Skill = {
    name: parsed.name,
    description: parsed.description ?? "",
    prompt: parsed.prompt,
    enabled: parsed.enabled ?? true
  };
  const idx = skills.findIndex((s) => s.name === skill.name);
  if (idx >= 0) skills[idx] = skill;
  else skills.push(skill);
  saveMockSkills(skills);
  return skill.name;
}

/** 启停某个技能 */
export async function toggleSkill(name: string, enabled: boolean): Promise<void> {
  if (inTauri) return invoke("toggle_skill", { name, enabled });
  if ((await backendMode()) === "server") {
    await request(`/skills/${encodeURIComponent(name)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ enabled })
    });
    return;
  }
  const skills = loadMockSkills();
  const skill = skills.find((s) => s.name === name);
  if (skill) skill.enabled = enabled;
  saveMockSkills(skills);
}

/** 删除某个技能 */
export async function deleteSkill(name: string): Promise<void> {
  if (inTauri) return invoke("delete_skill", { name });
  if ((await backendMode()) === "server") {
    await request(`/skills/${encodeURIComponent(name)}`, { method: "DELETE" });
    return;
  }
  saveMockSkills(loadMockSkills().filter((s) => s.name !== name));
}

// ---------- 自由导入与附件读取 ----------

/** File 转后端通用字节负载；所有二进制导入共用同一读取路径。 */
async function fileBytes(file: File): Promise<number[]> {
  return Array.from(new Uint8Array(await file.arrayBuffer()));
}

/** 解析 Excel 成绩表（xlsx / xls / ods / csv）为二维字符串网格。 */
export async function parseExcel(file: File): Promise<string[][]> {
  if (file.size > 16 * 1024 * 1024) throw new Error("表格超过 16MB，请拆分后再试");
  const data = await fileBytes(file);
  if (inTauri) return invoke<string[][]>("parse_excel", { data });
  if ((await backendMode()) === "server") {
    return postJson<string[][]>("/parse_excel", { fileName: file.name, data });
  }
  throw new Error("解析成绩表需要桌面模式或服务端模式");
}

/** 后端提取 PDF / DOCX / TXT / MD 正文，不自动保存为证明材料。 */
export async function parseDocument(file: File): Promise<string> {
  if (file.size > 16 * 1024 * 1024) throw new Error("文件超过 16MB，请压缩或拆分后再试");
  const data = await fileBytes(file);
  if (inTauri) return invoke<string>("parse_document", { fileName: file.name, data });
  if ((await backendMode()) === "server") {
    return postJson<string>("/parse_document", { fileName: file.name, data });
  }
  throw new Error("解析文档需要桌面模式或服务端模式");
}

/** 字节数组 → base64（分块避免栈溢出） */
function bytesToBase64(bytes: number[]): string {
  let binary = "";
  const chunk = 8192;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.slice(i, i + chunk));
  }
  return btoa(binary);
}

/** 根据文件扩展名推断浏览器可识别的图片 MIME。
 * 不能使用 image/*：它是通配符而不是真实类型，img 无法据此解码。 */
function imageMimeOf(path: string): string {
  const extension = path.split("?")[0].split(".").pop()?.toLowerCase();
  const mimeByExtension: Record<string, string> = {
    jpg: "image/jpeg",
    jpeg: "image/jpeg",
    png: "image/png",
    webp: "image/webp",
    gif: "image/gif",
    bmp: "image/bmp",
    svg: "image/svg+xml"
  };
  return mimeByExtension[extension ?? ""] ?? "image/jpeg";
}

/** 页面内照片预览地址：桌面走受限 asset 协议，浏览器走附件内容接口。
 * 与 readAttachmentDataUri 分离：预览不转 base64，下载简历时才嵌入 data URI。 */
export async function readAttachmentPreviewUrl(path: string): Promise<string> {
  if (!path || path.startsWith("data:")) return path;
  if (inTauri) return convertFileSrc(path);
  if ((await backendMode()) === "server") {
    return `/api/attachments/content?path=${encodeURIComponent(path)}`;
  }
  return path;
}

/** 读取附件为 data URI（仅用于下载可独立打开的简历 HTML）。
 * mock 模式下附件本身存的就是 data URL，直接返回。 */
export async function readAttachmentDataUri(path: string): Promise<string> {
  const mime = imageMimeOf(path);
  if (inTauri) {
    const bytes = await invoke<number[]>("read_attachment", { path });
    return `data:${mime};base64,${bytesToBase64(bytes)}`;
  }
  if ((await backendMode()) === "server") {
    const bytes = await postJson<number[]>("/attachments/read", { path });
    return `data:${mime};base64,${bytesToBase64(bytes)}`;
  }
  return path;
}
