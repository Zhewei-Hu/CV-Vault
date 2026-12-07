// 简历模块类型定义：模板元数据与数据契约。
// 三个文件职责：types.ts（类型）/ templates.ts（模板库）/ renderer.ts（经典渲染器）。
import type { Category } from "../types";

/** 简历模板：内置与自定义统一为 XML 原文 + 解析出的元数据 */
export interface ResumeTemplate {
  id: string;
  name: string;
  description: string;
  /** 模板引用到的条目类别（用于默认预选清单），解析自 XML 的 section@source */
  sections: Category[];
  /** XML 模板原文（作为设计范例交给 AI 学习；经典渲染器也直接解析它） */
  xml: string;
  /** 是否内置（内置不可删除，可下载为自定义起点） */
  builtin?: boolean;
}
