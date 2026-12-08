// 简历模块类型定义：模板元数据与数据契约。
// 三个文件职责：types.ts（类型）/ templates.ts（模板库）/ renderer.ts（经典渲染器）。
import type { Category } from "../types";

/** 用户上传的 AI 参考文件：原文件用于再次下载，页面图用于视觉模型复刻。 */
export interface ResumeTemplateReference {
  fileName: string;
  mimeType: string;
  originalDataUri: string;
  /** 最多三页，JPEG data URI；只发送这些压缩页面给模型 */
  pageImages: string[];
  /** PDF / DOCX 可提取的参考文字；参考内容不能作为简历数据来源 */
  text: string;
  /** 自动检测到的全高侧栏、栏宽和主色，帮助模型避免改变页面骨架 */
  layoutHint?: string;
  /** 首次复刻后缓存的固定版式；相同输入直接复用，不再随机生成 */
  generatedHtml?: string;
  generationFingerprint?: string;
  pageCount: number;
  totalPages: number;
  createdAt: number;
}

/** 简历模板：内置/旧版自定义使用 XML；参考模板额外携带页面图与原始文件。 */
export interface ResumeTemplate {
  id: string;
  name: string;
  description: string;
  /** 模板引用到的条目类别（用于默认预选清单），解析自 XML 的 section@source */
  sections: Category[];
  /** XML 模板原文；AI 参考模板为空字符串，不支持经典渲染。 */
  xml: string;
  /** 是否内置（内置不可删除，可下载为自定义起点） */
  builtin?: boolean;
  reference?: ResumeTemplateReference;
}
