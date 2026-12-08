// 经典渲染器：XML 模板 → 内联样式 HTML（确定性程序渲染，不经过 AI）。
//
// 与 AI 生成（src-tauri/src/agent/resume.rs）是两条独立通道：
// - AI 生成：模板作为设计范例，模型直接写 HTML，排版自由度最高；
// - 经典渲染：本文件按 XML 规则机械渲染，零成本、零延迟、结果完全确定。
// 要改排版样式只动本文件；要改设计语言改后端的 prompts/resume.rs。
import type { Category, Entry, Profile } from "../types";
import { CATEGORY_LABELS } from "../types";
import type { ResumeTemplate } from "./types";

/** HTML 转义：用户输入的标题 / 描述可能包含 <>&" 等字符 */
function esc(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** 个人信息区：姓名大字 + 教育信息行 + 联系方式行（缺失字段自动省略）。
 * 有照片且模板开启 photo 时改为左右两栏：左侧文字、右上角 25mm × 35mm 一寸照。 */
function renderHeader(
  profile: Profile,
  primary: string,
  photoDataUri?: string,
  showPhoto = false
): string {
  const edu = [profile.school, profile.major, profile.degree, profile.gradeYear]
    .filter(Boolean)
    .map(esc)
    .join(" · ");
  const contact = [
    profile.phone,
    profile.email,
    profile.location,
    profile.political
  ]
    .filter(Boolean)
    .map(esc)
    .join(" · ");
  const textBlock = `
<h1 style="margin:0;font-size:26px;color:${primary};">${esc(profile.name || "（未填写姓名）")}</h1>
${edu ? `<p style="margin:4px 0 2px;color:#333;font-size:13px;">${edu}</p>` : ""}
${contact ? `<p style="margin:0;color:#777;font-size:12px;">${contact}</p>` : ""}
${profile.intention ? `<p style="margin:4px 0 0;color:${primary};font-size:13px;">意向：${esc(profile.intention)}</p>` : ""}`;
  // 照片模式：左右两栏，证件照右侧带主题色描边，打印时清晰
  if (showPhoto && photoDataUri) {
    return `<div style="display:flex;align-items:flex-start;justify-content:space-between;gap:16px;margin-bottom:18px;text-align:left;">
<div style="flex:1;min-width:0;">${textBlock}
</div>
<img src="${photoDataUri}" alt="一寸证件照" width="95" height="132" style="width:25mm;height:35mm;object-fit:cover;object-position:center;border:1px solid ${primary};border-radius:4px;padding:2px;margin:0;flex-shrink:0;align-self:flex-start;"/>
</div>`;
  }
  return `<div style="text-align:center;margin-bottom:18px;">${textBlock}
</div>`;
}

/** 章节标题：左侧主题色竖条 */
function sectionTitle(title: string, primary: string): string {
  return `<h2 style="border-left:4px solid ${primary};padding-left:8px;font-size:16px;color:#222;margin:18px 0 10px;">${esc(title)}</h2>`;
}

/** 单条成果：标题 + 级别徽章 + 右侧日期 + 描述 */
function renderEntry(e: Entry, primary: string): string {
  const dates = e.endDate ? `${e.startDate} ~ ${e.endDate}` : e.startDate;
  const badge = e.level
    ? `<span style="background:${primary};color:#fff;border-radius:4px;padding:0 6px;font-size:11px;margin-left:6px;">${esc(e.level)}</span>`
    : "";
  return `<div style="margin-bottom:10px;">
<div style="display:flex;justify-content:space-between;align-items:baseline;gap:8px;">
<strong style="font-size:14px;color:#111;">${esc(e.title)}${badge}</strong>
<span style="color:#888;font-size:12px;white-space:nowrap;">${esc(dates)}</span>
</div>
${e.description ? `<p style="margin:2px 0 0;color:#555;font-size:13px;">${esc(e.description)}</p>` : ""}
</div>`;
}

/** 渲染一个 section 元素 → HTML；无内容的章节跳过返回空串 */
function renderSection(
  el: Element,
  profile: Profile,
  selected: Entry[],
  primary: string
): string {
  const title = el.getAttribute("title") ?? "章节";
  // fields="bio"：档案字段型章节（当前支持 bio）
  const fields = el.getAttribute("fields");
  if (fields === "bio") {
    if (!profile.bio?.trim()) return "";
    return `${sectionTitle(title, primary)}<p style="color:#444;font-size:13px;line-height:1.7;margin:0;">${esc(profile.bio)}</p>`;
  }
  // source="category"：成果条目型章节
  const source = el.getAttribute("source") as Category | null;
  if (source && source in CATEGORY_LABELS) {
    const items = selected
      .filter((e) => e.category === source)
      .sort((a, b) => b.startDate.localeCompare(a.startDate));
    if (items.length === 0) return "";
    return `${sectionTitle(title, primary)}${items
      .map((e) => renderEntry(e, primary))
      .join("")}`;
  }
  return "";
}

/**
 * 主渲染入口：返回简历正文的内联样式 HTML 片段。
 * 预览直接 v-html；下载时外层包完整文档（renderResumeDocument）。
 * photoDataUri：证件照（base64 data URI），仅当模板 header 声明 photo="true" 时渲染。
 */
export function renderResumeHtml(
  template: ResumeTemplate,
  profile: Profile,
  selected: Entry[],
  photoDataUri?: string
): string {
  const doc = new DOMParser().parseFromString(template.xml, "application/xml");
  const primary = doc.querySelector("style")?.getAttribute("primary") ?? "#2b5ce7";
  const blocks: string[] = [];
  for (const el of doc.documentElement.children) {
    if (el.tagName === "header") {
      const wantPhoto = el.getAttribute("photo") === "true";
      blocks.push(renderHeader(profile, primary, photoDataUri, wantPhoto));
    } else if (el.tagName === "section") {
      blocks.push(renderSection(el, profile, selected, primary));
    }
  }
  return blocks.filter(Boolean).join("\n");
}

/** 包装为完整 HTML 文档：下载后浏览器打开即可打印成 PDF */
export function renderResumeDocument(
  template: ResumeTemplate,
  profile: Profile,
  selected: Entry[],
  photoDataUri?: string
): string {
  const body = renderResumeHtml(template, profile, selected, photoDataUri);
  return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8"/>
<title>简历-${template.name}-${profile.name || "未命名"}</title>
</head>
<body style="max-width:760px;margin:0 auto;padding:36px 24px;font-family:'Microsoft YaHei','PingFang SC',sans-serif;background:#fff;">
${body}
</body>
</html>`;
}
