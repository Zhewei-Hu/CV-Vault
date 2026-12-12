// 统一的成果条目数据模型：前端 mock 与 Rust SQLite 层共用同一结构
export type Category =
  | "course"
  | "competition"
  | "research"
  | "project"
  | "volunteer"
  | "certificate"
  | "internship";

export const CATEGORY_LABELS: Record<Category, string> = {
  course: "课程成绩",
  competition: "竞赛",
  research: "科研",
  project: "项目",
  volunteer: "志愿服务",
  certificate: "证书",
  internship: "实习"
};

export const LEVELS = ["校级", "省级", "国家级", "国际级"] as const;

export interface Entry {
  id: string;
  category: Category;
  title: string;
  /** ISO 日期，必填 */
  startDate: string;
  endDate?: string;
  /** 级别：校级 / 省级 / 国家级 / 国际级 */
  level?: string;
  description?: string;
  tags: string[];
  /** 本地证明文件路径 */
  attachmentPath?: string;
  /** 弹性扩展字段（JSON）：不确定结构的数据放这里，
   * 如成绩表明细 {score: 92, credit: 3}、来源标记 {source: "excel"} */
  extras?: Record<string, unknown>;
  createdAt: string;
}

export function newEntryId(): string {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

// ---------- 个人信息档案 ----------
// 字段参考求职网站的基本信息结构，首次使用时登记（类似注册流程），
// 存后端 profile 键值表；简历生成器与 AI 提示词直接引用。

/** 个人信息档案：所有字段可选，name 为最小可用单位 */
export interface Profile {
  name: string;
  gender?: string;
  /** 出生年月（YYYY-MM） */
  birth?: string;
  phone?: string;
  email?: string;
  /** 现居地（如 北京） */
  location?: string;
  /** 政治面貌（群众 / 共青团员 / 中共党员等） */
  political?: string;
  school?: string;
  major?: string;
  /** 学历：本科 / 硕士 / 博士等 */
  degree?: string;
  /** 年级（如 2023级 / 大三） */
  gradeYear?: string;
  /** 求职 / 升学意向 */
  intention?: string;
  /** 证件照附件路径（简历渲染用，attachments 目录内文件） */
  photo?: string;
  /** 自我评价 / 个人简介 */
  bio?: string;
}

/** 空档案：首次使用时从它开始填写 */
export const EMPTY_PROFILE: Profile = { name: "" };

/** 个人信息字段清单：表单与展示共用（label 即界面文案） */
export const PROFILE_FIELDS: { key: keyof Profile; label: string }[] = [
  { key: "name", label: "姓名" },
  { key: "gender", label: "性别" },
  { key: "birth", label: "出生年月" },
  { key: "phone", label: "手机" },
  { key: "email", label: "邮箱" },
  { key: "location", label: "现居地" },
  { key: "political", label: "政治面貌" },
  { key: "school", label: "学校" },
  { key: "major", label: "专业" },
  { key: "degree", label: "学历" },
  { key: "gradeYear", label: "年级" },
  { key: "intention", label: "求职意向" }
];

/** 档案 ↔ 后端键值映射：只保留非空字段 */
export function profileToMap(p: Profile): Record<string, string> {
  const map: Record<string, string> = {};
  for (const [k, v] of Object.entries(p)) {
    if (typeof v === "string" && v.trim()) map[k] = v.trim();
  }
  return map;
}

export function profileFromMap(map: Record<string, string>): Profile {
  return { ...EMPTY_PROFILE, ...map } as Profile;
}

// ---------- 本地账号与登录会话 ----------

/** 可安全展示给前端的账号信息（不含密码哈希 / salt） */
export interface AuthUser {
  id: string;
  name: string;
  email: string;
  /** 由后端按 CVVAULT_ADMIN_EMAILS 计算，前端不能自行声明 */
  isAdmin: boolean;
}

/** 管理员可见的账号元数据，不含个人档案、附件或 AI 密钥 */
export interface ManagedUser extends AuthUser {
  createdAt: string;
  disabledAt: string | null;
}

/** 登录 / 注册成功后的会话；token 存 localStorage 用于重启恢复 */
export interface AuthSession {
  token: string;
  user: AuthUser;
}

// ---------- AI 技能（Skill）----------

/** AI 技能：可导入的能力扩展包（提示词片段 + 启停开关） */
export interface Skill {
  name: string;
  description: string;
  /** 注入智能体系统提示词的片段（技能核心内容） */
  prompt: string;
  enabled: boolean;
}
