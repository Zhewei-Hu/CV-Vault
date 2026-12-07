// 个人侧写（memory）：从档案与个人信息自动归纳用户画像。
// 前端展示在首页「个人侧写」卡片；后端 prompts/register.rs 有同规则的
// 提示词版本，注入 AI 对话，让它了解用户结构与缺口。
import type { Entry, Profile } from "../types";
import { CATEGORY_LABELS } from "../types";

export interface Portrait {
  /** 成果结构概述（各类别条数） */
  structure: string;
  /** 最近动态（时间最近的 3 条） */
  recent: string;
  /** 档案缺口（七类中数量为 0 的类别） */
  gaps: string[];
  /** 意向 */
  intention: string;
  /** 国家级 / 国际级成果数 */
  topLevel: number;
}

export function buildPortrait(entries: Entry[], profile: Profile | null): Portrait {
  const counts = new Map<string, number>();
  let topLevel = 0;
  for (const e of entries) {
    counts.set(e.category, (counts.get(e.category) ?? 0) + 1);
    if (e.level === "国家级" || e.level === "国际级") topLevel++;
  }
  const structure = [...counts.entries()]
    .sort((a, b) => b[1] - a[1])
    .map(([c, n]) => `${CATEGORY_LABELS[c as Entry["category"]]} ${n} 条`)
    .join("；");
  const gaps = Object.entries(CATEGORY_LABELS)
    .filter(([c]) => !counts.has(c))
    .map(([, label]) => label);
  const recent = [...entries]
    .sort((a, b) => b.startDate.localeCompare(a.startDate))
    .slice(0, 3)
    .map((e) => `${e.title}（${e.startDate}）`)
    .join("；");
  return {
    structure: structure || "暂无成果",
    recent: recent || "暂无动态",
    gaps,
    intention: profile?.intention || "未登记",
    topLevel
  };
}
