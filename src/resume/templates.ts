// 简历模板库：XML 结构化模板（内置三版 + 自定义上传 / 下载 / 持久化）。
//
// 模块分工（方便修改，各动各的）：
// - types.ts     模板类型定义
// - templates.ts 本文件：模板数据与校验
// - renderer.ts  经典确定性渲染（XML → HTML）
// - AI 生成通道在后端 src-tauri/src/agent/prompts/resume.rs（改设计语言动它）
//
// 模板是一份 XML 文档，描述「简历的章节结构与配色」：
//   <resume>
//     <meta name="保研版" description="..."/>
//     <style primary="#2b5ce7"/>            主题色
//     <header layout="centered" photo="true"/>  个人信息区（引用用户档案）
//     <section title="个人简介" fields="bio"/>     引用档案字段
//     <section title="科研经历" source="research"/> 引用某类别的成果条目
//   </resume>
// 经典渲染器直接解析它；AI 生成则把它当设计范例学习。
import type { Category } from "../types";
import { CATEGORY_LABELS } from "../types";
import type { ResumeTemplate } from "./types";
import { accountStorageKey } from "../services/accountScope";

export type { ResumeTemplate } from "./types";

// ---------- 内置模板（XML 原文） ----------

const BAOYAN_XML = `<resume>
  <meta name="保研版" description="突出科研立项、竞赛获奖与学业排名，适合推免 / 夏令营申请"/>
  <style primary="#2b5ce7"/>
  <header layout="centered" photo="true"/>
  <section title="个人简介" fields="bio"/>
  <section title="科研经历" source="research"/>
  <section title="竞赛获奖" source="competition"/>
  <section title="证书与荣誉" source="certificate"/>
  <section title="课程成绩" source="course"/>
  <section title="项目经验" source="project"/>
  <section title="实习经历" source="internship"/>
  <section title="志愿服务" source="volunteer"/>
</resume>`;

const JOB_XML = `<resume>
  <meta name="求职版" description="突出实习经历、项目经验与技能证书，适合校招 / 实习投递"/>
  <style primary="#16a34a"/>
  <header layout="centered" photo="true"/>
  <section title="个人简介" fields="bio"/>
  <section title="实习经历" source="internship"/>
  <section title="项目经验" source="project"/>
  <section title="技能证书" source="certificate"/>
  <section title="竞赛获奖" source="competition"/>
  <section title="科研经历" source="research"/>
  <section title="课程成绩" source="course"/>
  <section title="志愿服务" source="volunteer"/>
</resume>`;

const SCHOLARSHIP_XML = `<resume>
  <meta name="奖学金版" description="突出课程成绩、荣誉奖项与志愿服务，适合评奖评优申报"/>
  <style primary="#d97706"/>
  <header layout="centered" photo="true"/>
  <section title="个人简介" fields="bio"/>
  <section title="课程成绩" source="course"/>
  <section title="荣誉与证书" source="certificate"/>
  <section title="竞赛获奖" source="competition"/>
  <section title="志愿服务" source="volunteer"/>
  <section title="科研经历" source="research"/>
  <section title="项目经验" source="project"/>
  <section title="实习经历" source="internship"/>
</resume>`;

/** 从 XML 解析模板元数据（名称 / 描述 / 引用类别）；解析失败返回 null */
function parseTemplateMeta(
  id: string,
  xml: string,
  builtin: boolean
): ResumeTemplate | null {
  const doc = new DOMParser().parseFromString(xml, "application/xml");
  if (doc.querySelector("parsererror") || doc.documentElement.tagName !== "resume") {
    return null;
  }
  const meta = doc.querySelector("meta");
  const sections = [...doc.querySelectorAll("section[source]")]
    .map((s) => s.getAttribute("source") as Category)
    .filter((c) => c in CATEGORY_LABELS);
  return {
    id,
    name: meta?.getAttribute("name") ?? "未命名模板",
    description: meta?.getAttribute("description") ?? "",
    sections,
    xml,
    builtin
  };
}

/** 内置三大版本模板（解析自上方 XML 原文） */
export const BUILTIN_TEMPLATES: ResumeTemplate[] = [
  parseTemplateMeta("baoyan", BAOYAN_XML, true)!,
  parseTemplateMeta("job", JOB_XML, true)!,
  parseTemplateMeta("scholarship", SCHOLARSHIP_XML, true)!
];

/** 校验用户上传的 XML 并生成自定义模板；不合法返回错误文案 */
export function templateFromXml(id: string, xml: string): ResumeTemplate | string {
  const tpl = parseTemplateMeta(id, xml, false);
  if (!tpl) {
    return "模板解析失败：必须是根元素为 <resume> 的合法 XML";
  }
  if (
    !tpl.xml.includes("<header") &&
    tpl.sections.length === 0 &&
    !tpl.xml.includes("fields=")
  ) {
    return "模板内容为空：至少需要 <header> 或一个 <section>";
  }
  return tpl;
}

// ---------- 自定义模板持久化（localStorage） ----------

const CUSTOM_KEY = "cvvault-resume-templates";

function customKey(): string {
  return accountStorageKey(CUSTOM_KEY);
}

/** 载入用户上传的自定义模板；解析失败返回空列表 */
export function loadCustomTemplates(): ResumeTemplate[] {
  const raw = localStorage.getItem(customKey());
  if (!raw) return [];
  try {
    return JSON.parse(raw) as ResumeTemplate[];
  } catch {
    return [];
  }
}

/** 保存自定义模板列表（上传 / 删除后调用） */
export function saveCustomTemplates(list: ResumeTemplate[]): void {
  localStorage.setItem(customKey(), JSON.stringify(list));
}
