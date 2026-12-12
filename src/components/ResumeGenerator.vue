<script setup lang="ts">
// 简历生成器：选模板 → 自动预选条目 → 微调勾选 → 预览（渲染 HTML）/ 下载。
// 模板分为内置/自定义 XML（经典渲染 + AI）和用户参考文件（仅 AI 复刻）；
// 个人信息直接引用「个人信息」页登记的档案，不重复填写。
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { Category, Entry, Profile } from "../types";
import { CATEGORY_LABELS } from "../types";
import {
  backendMode,
  loadProfile,
  readAttachmentDataUri,
  type BackendMode
} from "../services/data";
import {
  generateResume,
  loadAIConfig,
  polishEntries,
  type ResumeLanguage
} from "../services/ai";
import {
  BUILTIN_TEMPLATES,
  loadCustomTemplates,
  saveCustomTemplates,
  templateFromXml
} from "../resume/templates";
import { renderResumeDocument, renderResumeHtml } from "../resume/renderer";
import type { ResumeTemplate } from "../resume/types";
import { exportResumePdf } from "../resume/pdf";
import {
  dataUriToBlob,
  loadReferenceTemplates,
  referenceTemplateFromFile,
  saveReferenceTemplate
} from "../resume/reference";
import { downloadBlob, downloadText } from "../utils/download";
import { normalizePortrait } from "../utils/portraitPhoto";

const props = defineProps<{
  /** 档案库全部条目（由父组件传入，与时间线同源） */
  entries: Entry[];
  /** 页面通过 v-show 保留状态；激活时刷新个人档案但不中断后台生成。 */
  active: boolean;
}>();

// ---------- 个人信息档案（在「个人信息」页登记） ----------

const profile = ref<Profile | null>(null);

/** 预览和导出共用裁剪后的一寸 295 × 413 data URI，绝不直接渲染原图。 */
const photoPreviewUrl = ref<string | undefined>(undefined);
const photoError = ref("");
let photoLoadTask: Promise<void> | undefined;

/** 后端模式：mock 降级下 AI 润色不可用 */
const mode = ref<BackendMode>("mock");

/** 读取并规范化证件照；旧版原图也会在这里先裁剪再进入简历。 */
async function loadPhoto(path: string | undefined): Promise<void> {
  photoError.value = "";
  if (!path) {
    photoPreviewUrl.value = undefined;
    return;
  }
  try {
    const source = await readAttachmentDataUri(path);
    photoPreviewUrl.value = (await normalizePortrait(source)).dataUri;
  } catch (e) {
    photoPreviewUrl.value = undefined;
    photoError.value = e instanceof Error ? e.message : String(e);
  }
}

async function refreshProfile(): Promise<void> {
  profile.value = await loadProfile();
  photoLoadTask = loadPhoto(profile.value?.photo);
  await photoLoadTask;
}

onMounted(async () => {
  mode.value = await backendMode();
  await refreshProfile();
  try {
    const references = await loadReferenceTemplates();
    const ids = new Set(customTemplates.value.map((item) => item.id));
    customTemplates.value = [
      ...customTemplates.value,
      ...references.filter((item) => !ids.has(item.id))
    ];
  } catch (error) {
    flash(`参考模板读取失败：${error instanceof Error ? error.message : String(error)}`, "error");
  }
});

// ---------- 模板选择 ----------

/** 内置 + 用户上传的自定义模板合集（过滤掉旧版 markdown 模板的残留数据） */
const customTemplates = ref<ResumeTemplate[]>(
  loadCustomTemplates().filter((t) => typeof t.xml === "string")
);
const templates = computed<ResumeTemplate[]>(() => [
  ...BUILTIN_TEMPLATES,
  ...customTemplates.value
]);
const selectedId = ref(BUILTIN_TEMPLATES[0].id);

const template = computed<ResumeTemplate>(
  () =>
    templates.value.find((t) => t.id === selectedId.value) ??
    BUILTIN_TEMPLATES[0]
);
const isReferenceTemplate = computed(() => Boolean(template.value.reference));

// ---------- 条目勾选（模板切换时按章节类别自动预选） ----------

/** 选中的条目 id 集合 */
const selectedIds = ref<Set<string>>(new Set());

/** 模板默认预选：XML 章节里引用到的类别的条目全部选中 */
function presetSelection(): void {
  const cats = new Set(template.value.sections);
  selectedIds.value = new Set(
    props.entries.filter((e) => cats.has(e.category)).map((e) => e.id)
  );
}

watch(selectedId, presetSelection, { immediate: true });
// 档案变化时清掉已不存在的条目勾选
watch(
  () => props.entries,
  (list) => {
    const ids = new Set(list.map((e) => e.id));
    selectedIds.value = new Set(
      [...selectedIds.value].filter((id) => ids.has(id))
    );
  }
);

function toggleEntry(id: string): void {
  if (selectedIds.value.has(id)) {
    selectedIds.value.delete(id);
  } else {
    selectedIds.value.add(id);
  }
  // 触发 Set 响应式更新
  selectedIds.value = new Set(selectedIds.value);
}

const selectedEntries = computed(() =>
  props.entries.filter((e) => selectedIds.value.has(e.id))
);

// ---------- AI 润色（id → 润色后描述，只影响渲染不写库） ----------

/** 润色结果映射：条目 id → 简历语言描述 */
const polished = ref<Map<string, string>>(new Map());
const polishing = ref(false);

/** 润色：把选中条目交给后端 polish 通道，结果叠加到预览上 */
async function onPolish(): Promise<void> {
  if (polishing.value || selectedEntries.value.length === 0) return;
  polishing.value = true;
  notice.value = "";
  try {
    const result = await polishEntries(loadAIConfig(), selectedEntries.value);
    if (result.size === 0) {
      flash("AI 没有返回可用的润色结果，请重试");
      return;
    }
    polished.value = result;
    flash(`已润色 ${result.size} 条描述（只影响本页渲染，未改动档案）`);
  } catch (e) {
    flash(e instanceof Error ? e.message : String(e));
  } finally {
    polishing.value = false;
  }
}

/** 还原：丢弃润色结果，回到档案原文 */
function onUnpolish(): void {
  polished.value = new Map();
  flash("已还原为档案原文");
}

/** 渲染用条目：润色过的描述覆盖原文（不改动档案数据） */
const displayEntries = computed(() =>
  selectedEntries.value.map((e) =>
    polished.value.has(e.id) ? { ...e, description: polished.value.get(e.id) } : e
  )
);

/** 勾选清单按类别分组展示（沿用档案的类别顺序） */
const groupedEntries = computed(() => {
  const groups: { cat: Category; label: string; items: Entry[] }[] = [];
  for (const [cat, label] of Object.entries(CATEGORY_LABELS) as [
    Category,
    string
  ][]) {
    const items = props.entries.filter((e) => e.category === cat);
    if (items.length > 0) groups.push({ cat, label, items });
  }
  return groups;
});

// ---------- 预览与导出 ----------

// ---------- 生成模式：AI 生成（模型写 HTML）/ 经典渲染（程序解析模板） ----------

const genMode = ref<"ai" | "classic">("ai");
/** AI 简历输出语言；经典渲染始终遵循 XML 模板原文。 */
const outputLanguage = ref<ResumeLanguage>("zh");
/** 用户给 AI 的附加需求 / 修改意见 */
const instructions = ref("");
/** 原始 AI 结果保留 __PHOTO__，便于下载时换成内嵌 data URI */
const aiRawHtml = ref("");
/** 页面预览结果使用裁剪后的证件照 data URI */
const aiHtml = ref("");
const generating = ref(false);
const aiStale = ref(false);
const generationProgress = ref(0);
const generationStage = ref("");
const generationProgressDisplay = computed(() => Math.floor(generationProgress.value));
let generationTimer: number | undefined;
let generationStartedAt = 0;

function stopGenerationTimer(): void {
  if (generationTimer !== undefined) window.clearInterval(generationTimer);
  generationTimer = undefined;
}

/** 从 0 开始连续缓动，不设置阶段起点或固定等待上限；真实完成时才到 100。 */
function startGenerationTimer(): void {
  stopGenerationTimer();
  generationStartedAt = performance.now();
  generationTimer = window.setInterval(() => {
    const elapsed = performance.now() - generationStartedAt;
    const next = 100 * (1 - Math.exp(-elapsed / 15000));
    if (next > generationProgress.value) generationProgress.value = next;
  }, 100);
}

function updateGenerationStage(progress: number): void {
  if (progress === 0) generationStage.value = "";
  else if (progress < 25) generationStage.value = "正在整理个人信息、成果与生成要求";
  else if (progress < 40) generationStage.value = "正在连接 AI 服务";
  else if (progress < 90) generationStage.value = "AI 正在生成简历，请稍候";
  else if (progress < 100) generationStage.value = "正在渲染简历预览";
  else generationStage.value = "简历生成完成";
}

function updateGenerationProgress(progress: number): void {
  generationProgress.value = progress;
  updateGenerationStage(progress);
}

function currentReferenceFingerprint(): string {
  return JSON.stringify({
    profile: profile.value ? { ...profile.value, photo: undefined } : null,
    entries: displayEntries.value,
    instructions: instructions.value.trim(),
    language: outputLanguage.value,
    hasPhoto: Boolean(photoPreviewUrl.value)
  });
}

const hasReferenceCache = computed(() => Boolean(template.value.reference?.generatedHtml));
const hasMatchingReferenceCache = computed(() => {
  const reference = template.value.reference;
  return Boolean(
    reference?.generatedHtml &&
      reference.generationFingerprint === currentReferenceFingerprint()
  );
});

watch([selectedIds, selectedId, outputLanguage], () => {
  aiStale.value = Boolean(aiHtml.value);
  if (!generating.value) updateGenerationProgress(0);
});

watch(selectedId, () => {
  if (!isReferenceTemplate.value) return;
  genMode.value = "ai";
  const reference = template.value.reference;
  if (
    reference?.generatedHtml &&
    reference.generationFingerprint === currentReferenceFingerprint()
  ) {
    aiRawHtml.value = reference.generatedHtml;
    aiHtml.value = fillPhoto(reference.generatedHtml);
    aiStale.value = false;
    updateGenerationProgress(100);
  } else {
    aiRawHtml.value = "";
    aiHtml.value = "";
    aiStale.value = false;
    updateGenerationProgress(0);
  }
});

// v-show 切换不会卸载组件；回到页面时仅刷新档案，正在生成的任务保持原状。
watch(() => props.active, async (active, previous) => {
  if (!active || previous || generating.value) return;
  try {
    await refreshProfile();
    if (aiRawHtml.value) aiHtml.value = fillPhoto(aiRawHtml.value);
  } catch (error) {
    flash(`个人信息刷新失败：${error instanceof Error ? error.message : String(error)}`, "error");
  }
});

/** 替换 AI 照片位，并固定为右上角一寸照物理尺寸 25mm × 35mm。 */
function fillPhoto(html: string, photoUrl = photoPreviewUrl.value): string {
  const placeholder = /<img\b[^>]*\bsrc\s*=\s*(["'])__PHOTO__\1[^>]*>/gi;
  if (!photoUrl) return html.replace(placeholder, "").replaceAll("__PHOTO__", "");
  if (isReferenceTemplate.value) {
    // 参考模板严格保留原标签的布局样式，只替换图片内容。
    return html
      .replace(placeholder, (tag) => tag.replace("__PHOTO__", photoUrl))
      .replaceAll("__PHOTO__", photoUrl);
  }
  const photoTag = `<img src="${photoUrl}" alt="一寸证件照" width="95" height="132" style="float:right;width:25mm;height:35mm;object-fit:cover;object-position:center;border:1px solid #7cb9a8;border-radius:4px;padding:2px;margin:0 0 12px 16px;flex-shrink:0;align-self:flex-start;justify-self:end;"/>`;
  return html.replace(placeholder, () => photoTag).replaceAll("__PHOTO__", photoUrl);
}

/** AI 生成：参考模板遵循模型温度要求并缓存版式；相同输入直接复用缓存。 */
async function onGenerate(): Promise<void> {
  if (generating.value || selectedEntries.value.length === 0) return;
  if (!profile.value?.name) {
    flash("请先到「个人信息」页填写姓名等基本信息");
    return;
  }
  const activeTemplate = template.value;
  const reference = activeTemplate.reference;
  const requestedLanguage = outputLanguage.value;
  generating.value = true;
  notice.value = "";
  updateGenerationProgress(0);
  startGenerationTimer();
  try {
    if (photoLoadTask) await photoLoadTask;
    const generationFingerprint = currentReferenceFingerprint();

    if (
      reference?.generatedHtml &&
      reference.generationFingerprint === generationFingerprint
    ) {
      aiRawHtml.value = reference.generatedHtml;
      aiHtml.value = fillPhoto(reference.generatedHtml);
      aiStale.value = false;
      updateGenerationProgress(100);
      flash("已复用该参考模板的固定版式，未重复调用 AI", "success");
      return;
    }

    const raw = await generateResume(
      loadAIConfig(),
      profile.value,
      displayEntries.value,
      activeTemplate.xml,
      Boolean(photoPreviewUrl.value),
      requestedLanguage,
      instructions.value,
      updateGenerationStage,
      reference
        ? {
            pageImages: reference.pageImages,
            text: reference.text,
            layoutHint: reference.layoutHint,
            baseHtml: reference.generatedHtml
          }
        : undefined
    );
    updateGenerationStage(95);
    await nextTick();

    let cacheSaved = true;
    if (reference) {
      const updatedTemplate: ResumeTemplate = {
        ...activeTemplate,
        reference: {
          ...reference,
          generatedHtml: raw,
          generationFingerprint
        }
      };
      customTemplates.value = customTemplates.value.map((item) =>
        item.id === activeTemplate.id ? updatedTemplate : item
      );
      try {
        await saveReferenceTemplate(updatedTemplate);
      } catch {
        cacheSaved = false;
      }
    }

    if (selectedId.value === activeTemplate.id) {
      aiRawHtml.value = raw;
      aiHtml.value = fillPhoto(raw);
      aiStale.value = currentReferenceFingerprint() !== generationFingerprint;
    }
    updateGenerationProgress(100);
    if (!cacheSaved) {
      flash("简历已生成，但固定版式保存失败；本次页面内仍可复用", "error");
    } else {
      flash(
        reference
          ? `已生成并保存${requestedLanguage === "en" ? "英文" : "中文"}固定版式；相同内容与语言再次生成时将直接复用`
          : `${requestedLanguage === "en" ? "英文" : "中文"}简历已生成，可直接下载 HTML 或 A4 PDF`,
        "success"
      );
    }
  } catch (e) {
    updateGenerationProgress(0);
    flash(e instanceof Error ? e.message : String(e), "error");
  } finally {
    stopGenerationTimer();
    generating.value = false;
  }
}

/** 预览 HTML：AI 模式用生成结果，经典模式用确定性渲染器 */
const previewHtml = computed(() => {
  if (genMode.value === "ai" && aiHtml.value) return aiHtml.value;
  if (isReferenceTemplate.value) return "";
  return renderResumeHtml(
    template.value,
    profile.value ?? { name: "" },
    displayEntries.value,
    photoPreviewUrl.value
  );
});

type NoticeKind = "info" | "success" | "error";

const notice = ref("");
const noticeKind = ref<NoticeKind>("info");
let noticeTimer: number | undefined;

/** 在导出按钮下方展示明确反馈；新提示不会被上一个提示的定时器提前清除。 */
function flash(text: string, kind: NoticeKind = "info"): void {
  if (noticeTimer !== undefined) window.clearTimeout(noticeTimer);
  notice.value = text;
  noticeKind.value = kind;
  noticeTimer = window.setTimeout(() => {
    notice.value = "";
    noticeTimer = undefined;
  }, kind === "error" ? 6000 : 4000);
}

onBeforeUnmount(() => {
  if (noticeTimer !== undefined) window.clearTimeout(noticeTimer);
  stopGenerationTimer();
});

/** AI 输出若不是完整文档则补外壳，保证预览和两种导出一致。 */
function ensureDocument(html: string): string {
  if (/<html[\s>]/i.test(html)) return html;
  const language = outputLanguage.value === "en" ? "en-US" : "zh-CN";
  return `<!DOCTYPE html>
<html lang="${language}">
<head><meta charset="utf-8"/></head>
<body style="margin:0;background:#fff;">${html}</body>
</html>`;
}

/** HTML 与 PDF 共用同一份导出文档，照片统一内嵌，避免两种结果不一致。 */
async function buildExportDocument(): Promise<string> {
  if (photoLoadTask) await photoLoadTask;
  let embeddedPhoto = photoPreviewUrl.value;
  if (!embeddedPhoto && profile.value?.photo) {
    const source = await readAttachmentDataUri(profile.value.photo);
    embeddedPhoto = (await normalizePortrait(source)).dataUri;
  }
  if (isReferenceTemplate.value) {
    if (!aiRawHtml.value) throw new Error("请先点击“AI 生成简历”复刻参考模板，再下载文件");
    return ensureDocument(fillPhoto(aiRawHtml.value, embeddedPhoto)).replace(
      /<html\b/i,
      '<html data-reference-resume="true"'
    );
  }
  if (genMode.value === "ai" && aiRawHtml.value) {
    return ensureDocument(fillPhoto(aiRawHtml.value, embeddedPhoto));
  }
  return renderResumeDocument(
    template.value,
    profile.value ?? { name: "" },
    displayEntries.value,
    embeddedPhoto
  );
}

function exportBaseName(): string {
  const languageSuffix = genMode.value === "ai" && outputLanguage.value === "en" ? "-英文版" : "";
  return `简历-${template.value.name}-${profile.value?.name || "未命名"}${languageSuffix}`;
}

async function downloadResume(): Promise<void> {
  try {
    const document = await buildExportDocument();
    await downloadText(`${exportBaseName()}.html`, document, "text/html;charset=utf-8");
    flash("下载成功：HTML 简历已导出，照片已内嵌", "success");
  } catch (error) {
    flash(`HTML 导出失败：${error instanceof Error ? error.message : String(error)}`, "error");
  }
}

const exportingPdf = ref(false);

async function downloadResumePdf(): Promise<void> {
  if (exportingPdf.value) return;
  exportingPdf.value = true;
  try {
    const document = await buildExportDocument();
    await exportResumePdf(`${exportBaseName()}.pdf`, document);
    flash("下载成功：A4 PDF 简历已导出", "success");
  } catch (error) {
    flash(`PDF 导出失败：${error instanceof Error ? error.message : String(error)}`, "error");
  } finally {
    exportingPdf.value = false;
  }
}

/** 下载当前 XML 或用户上传的原始参考文件。 */
async function downloadTemplate(): Promise<void> {
  try {
    const reference = template.value.reference;
    if (reference) {
      await downloadBlob(reference.fileName, dataUriToBlob(reference.originalDataUri));
      flash("下载成功：参考模板原文件已导出", "success");
      return;
    }
    await downloadText(`模板-${template.value.name}.xml`, template.value.xml, "application/xml");
    flash("模板已下载，可修改后重新上传");
  } catch (error) {
    flash(`模板导出失败：${error instanceof Error ? error.message : String(error)}`, "error");
  }
}

// ---------- 上传用户模板：XML 兼容经典渲染；DOCX / PDF / 图片作为 AI 参考 ----------

const templateInput = ref<HTMLInputElement | null>(null);
const templateImporting = ref(false);
const templateImportStatus = ref("");

function pickTemplate(): void {
  if (!templateImporting.value) templateInput.value?.click();
}

async function onTemplatePicked(event: Event): Promise<void> {
  const inputEl = event.target as HTMLInputElement;
  const file = inputEl.files?.[0];
  inputEl.value = "";
  if (!file || templateImporting.value) return;
  const id = `custom-${Date.now().toString(36)}`;

  if (/\.xml$/i.test(file.name) || file.type === "text/xml" || file.type === "application/xml") {
    try {
      const result = templateFromXml(id, await file.text());
      if (typeof result === "string") {
        flash(result, "error");
        return;
      }
      result.name = file.name.replace(/\.xml$/i, "") || result.name;
      customTemplates.value = [...customTemplates.value, result];
      saveCustomTemplates(customTemplates.value.filter((item) => !item.reference));
      selectedId.value = result.id;
      flash(`XML 模板「${result.name}」已导入，可使用经典渲染或 AI 生成`, "success");
    } catch (error) {
      flash(`模板导入失败：${error instanceof Error ? error.message : String(error)}`, "error");
    }
    return;
  }

  templateImporting.value = true;
  templateImportStatus.value = "正在读取参考文件…";
  try {
    const result = await referenceTemplateFromFile(
      id,
      file,
      (message) => (templateImportStatus.value = message)
    );
    customTemplates.value = [...customTemplates.value, result];
    let persisted = true;
    try {
      await saveReferenceTemplate(result);
    } catch {
      persisted = false;
    }
    selectedId.value = result.id;
    genMode.value = "ai";
    aiRawHtml.value = "";
    aiHtml.value = "";
    flash(
      persisted
        ? `参考模板「${result.name}」已导入，请点击“AI 生成简历”复刻`
        : "参考模板已导入，但浏览器无法持久保存；本次会话仍可使用",
      persisted ? "success" : "error"
    );
  } catch (error) {
    flash(`参考模板导入失败：${error instanceof Error ? error.message : String(error)}`, "error");
  } finally {
    templateImporting.value = false;
    templateImportStatus.value = "";
  }
}
</script>

<template>
  <div class="panel resume-panel">
    <div class="resume-grid">
      <!-- 左列：模板 + 条目勾选 -->
      <div class="resume-left">
        <div class="field">
          <label>模板</label>
          <select v-model="selectedId" :disabled="generating || templateImporting">
            <option v-for="t in templates" :key="t.id" :value="t.id">
              {{ t.name }}{{ t.builtin ? "" : t.reference ? "（AI参考）" : "（XML）" }}
            </option>
          </select>
          <p class="notice">{{ template.description }}</p>
          <p v-if="hasReferenceCache" class="notice">
            已保存固定版式；档案、成果和语言不变时直接复用，内容或语言变化时重新生成。
          </p>
          <p class="notice">
            内置模板支持经典渲染；DOCX、PDF、图片作为 AI 参考（需视觉模型，≤20MB，PDF 取前 3 页）；XML 上传保持兼容。
          </p>
          <div class="attachment-actions">
            <button type="button" class="secondary" :disabled="templateImporting" @click="pickTemplate">
              {{ templateImporting ? "解析中…" : "上传模板" }}
            </button>
            <button type="button" class="secondary" :disabled="templateImporting" @click="downloadTemplate">下载模板</button>
            <!-- XML 保留原路径；DOCX / PDF / 图片转换成 AI 参考页面图。 -->
            <input
              ref="templateInput"
              type="file"
              accept=".xml,text/xml,application/xml,.docx,application/vnd.openxmlformats-officedocument.wordprocessingml.document,.pdf,application/pdf,.png,.jpg,.jpeg,.webp,image/png,image/jpeg,image/webp"
              class="hidden-input"
              @change="onTemplatePicked"
            />
          </div>
          <p v-if="templateImporting" class="notice" role="status">{{ templateImportStatus }}</p>
        </div>

        <div class="field">
          <label for="resume-output-language">简历语言（AI 生成时生效）</label>
          <select
            id="resume-output-language"
            v-model="outputLanguage"
            :disabled="generating"
          >
            <option value="zh">中文</option>
            <option value="en">English（英文版）</option>
          </select>
          <p v-if="outputLanguage === 'en'" class="notice">
            AI 将用自然、专业的英文翻译并改写档案与成果；经典渲染仍使用 XML 模板原文。
          </p>
        </div>

        <div class="field">
          <label>需求 / 修改意见（AI 生成时生效）</label>
          <textarea
            v-model="instructions"
            placeholder="如：突出竞赛与科研、删掉志愿服务；排版改成左右两栏；整体更正式一些"
          ></textarea>
        </div>

        <div class="field">
          <label>成果条目（{{ selectedIds.size }} 项已选）</label>
          <div class="checklist">
            <div v-for="g in groupedEntries" :key="g.cat" class="checklist-group">
              <h4>{{ g.label }}</h4>
              <label v-for="e in g.items" :key="e.id" class="checklist-item">
                <input
                  type="checkbox"
                  :checked="selectedIds.has(e.id)"
                  @change="toggleEntry(e.id)"
                />
                <span>{{ e.title }}（{{ e.startDate }}）</span>
              </label>
            </div>
          </div>
        </div>
      </div>

      <!-- 右列：渲染预览与导出 -->
      <div class="resume-right">
        <div class="preview-head">
          <span class="notice">
            {{ genMode === "ai" ? `AI 生成 · ${outputLanguage === "en" ? "English" : "中文"}` : "经典渲染" }}{{ aiStale && genMode === "ai" ? "（内容或语言已变化，请重新生成）" : "" }}
          </span>
          <div class="attachment-actions">
            <!-- 生成模式切换：AI 直接写 HTML / 程序按模板渲染 -->
            <button
              type="button"
              class="secondary"
              :class="{ active: genMode === 'ai' }"
              @click="genMode = 'ai'"
            >
              AI 生成
            </button>
            <button
              v-if="!isReferenceTemplate"
              type="button"
              class="secondary"
              :class="{ active: genMode === 'classic' }"
              @click="genMode = 'classic'"
            >
              经典渲染
            </button>
            <button
              v-if="genMode === 'ai'"
              type="button"
              class="primary"
              :disabled="generating || mode === 'mock' || selectedEntries.length === 0"
              @click="onGenerate"
            >
              {{ generating ? `生成中 ${generationProgressDisplay}%` : isReferenceTemplate && hasMatchingReferenceCache ? "应用固定版式" : aiHtml ? "重新生成" : outputLanguage === "en" ? "生成英文简历" : "AI 生成简历" }}
            </button>
            <template v-else>
              <button
                type="button"
                class="secondary"
                :disabled="polishing || mode === 'mock' || selectedEntries.length === 0"
                @click="onPolish"
              >
                {{ polishing ? "润色中…" : "AI 润色" }}
              </button>
              <button
                v-if="polished.size > 0"
                type="button"
                class="secondary"
                @click="onUnpolish"
              >
                还原原文
              </button>
            </template>
            <button
              type="button"
              class="secondary"
              :disabled="exportingPdf || (isReferenceTemplate && !aiHtml)"
              @click="downloadResume"
            >
              下载 .html
            </button>
            <button
              type="button"
              class="primary"
              :disabled="exportingPdf || (isReferenceTemplate && !aiHtml)"
              @click="downloadResumePdf"
            >
              {{ exportingPdf ? "PDF 生成中…" : "下载 .pdf" }}
            </button>
          </div>
        </div>
        <div
          v-if="genMode === 'ai' && (generating || generationProgress === 100)"
          class="generation-progress"
          role="progressbar"
          aria-label="AI 简历生成进度"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="generationProgressDisplay"
          :aria-valuetext="generationStage"
        >
          <div class="progress-meta">
            <span>{{ generationStage }}</span>
            <strong>{{ generationProgressDisplay }}%</strong>
          </div>
          <div class="progress-track">
            <div class="progress-value" :style="{ width: `${generationProgress}%` }"></div>
          </div>
        </div>
        <!-- 紧邻操作区展示结果，避免提示藏在长预览之后而被忽略。 -->
        <p
          v-if="notice"
          class="resume-feedback"
          :class="noticeKind"
          :role="noticeKind === 'error' ? 'alert' : 'status'"
          aria-live="polite"
        >
          <span class="feedback-icon" aria-hidden="true">
            {{ noticeKind === "success" ? "✓" : noticeKind === "error" ? "!" : "i" }}
          </span>
          <span>{{ notice }}</span>
        </p>
        <!-- 个人信息缺失时提示去登记，避免生成无姓名的简历 -->
        <p v-if="profile && !profile.name" class="notice error">
          个人信息尚未登记：请先到「个人信息」页填写姓名等基本信息。
        </p>
        <p v-if="photoError" class="notice error">
          证件照读取失败：{{ photoError }}。本次可继续生成无照片版本，或到个人信息页重新上传。
        </p>
        <p v-if="selectedEntries.length === 0" class="notice">
          （尚未勾选任何成果条目）
        </p>
        <!-- 参考模板先展示原页面；生成后换成可编辑 HTML。 -->
        <div v-if="isReferenceTemplate && !aiHtml" class="reference-preview">
          <p><strong>AI 参考模板预览</strong></p>
          <p class="notice">
            当前仅用于 AI 复刻，需使用支持图片理解的模型。参考文件中的人物和经历不会写入你的简历。
          </p>
          <img
            v-if="template.reference?.pageImages[0]"
            :src="template.reference.pageImages[0]"
            alt="上传模板第一页预览"
          />
        </div>
        <div v-else class="resume-preview" v-html="previewHtml"></div>
      </div>
    </div>
  </div>
</template>
