<script setup lang="ts">
// 简历生成器：选模板 → 自动预选条目 → 微调勾选 → 预览（渲染 HTML）/ 下载。
// 模板是 XML 结构化文档（内置三版 + 自定义上传 / 下载）；
// 个人信息直接引用「个人信息」页登记的档案，不重复填写。
import { computed, onMounted, ref, watch } from "vue";
import type { Category, Entry, Profile } from "../types";
import { CATEGORY_LABELS } from "../types";
import {
  backendMode,
  loadProfile,
  readAttachmentDataUri,
  readAttachmentPreviewUrl,
  type BackendMode
} from "../services/data";
import { generateResume, loadAIConfig, polishEntries } from "../services/ai";
import {
  BUILTIN_TEMPLATES,
  loadCustomTemplates,
  saveCustomTemplates,
  templateFromXml
} from "../resume/templates";
import { renderResumeDocument, renderResumeHtml } from "../resume/renderer";
import type { ResumeTemplate } from "../resume/types";
import { exportResumePdf } from "../resume/pdf";
import { downloadText } from "../utils/download";

const props = defineProps<{
  /** 档案库全部条目（由父组件传入，与时间线同源） */
  entries: Entry[];
}>();

// ---------- 个人信息档案（在「个人信息」页登记） ----------

const profile = ref<Profile | null>(null);

/** 页面预览使用直接附件 URL；下载时再读取为可移植的 data URI */
const photoPreviewUrl = ref<string | undefined>(undefined);
const photoError = ref("");

/** 后端模式：mock 降级下 AI 润色不可用 */
const mode = ref<BackendMode>("mock");

/** 加载证件照：失败时显示明确提示，并提供无照片生成降级 */
async function loadPhoto(path: string | undefined): Promise<void> {
  photoError.value = "";
  if (!path) {
    photoPreviewUrl.value = undefined;
    return;
  }
  try {
    photoPreviewUrl.value = await readAttachmentPreviewUrl(path);
  } catch (e) {
    photoPreviewUrl.value = undefined;
    photoError.value = e instanceof Error ? e.message : String(e);
  }
}

onMounted(async () => {
  profile.value = await loadProfile();
  void loadPhoto(profile.value?.photo);
  mode.value = await backendMode();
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
/** 用户给 AI 的附加需求 / 修改意见 */
const instructions = ref("");
/** 原始 AI 结果保留 __PHOTO__，便于下载时换成内嵌 data URI */
const aiRawHtml = ref("");
/** 页面预览结果使用直接附件 URL */
const aiHtml = ref("");
const generating = ref(false);
const aiStale = ref(false);

watch([selectedIds, selectedId], () => {
  aiStale.value = Boolean(aiHtml.value);
});

/** 按用途填照片：页面预览用 URL，下载文档用 data URI */
function fillPhoto(html: string, photoUrl = photoPreviewUrl.value): string {
  if (!photoUrl) return html.replaceAll("__PHOTO__", "");
  return html.replaceAll("__PHOTO__", photoUrl);
}

/** AI 直接生成简历 HTML：模板作为设计范例交给模型学习 */
async function onGenerate(): Promise<void> {
  if (generating.value || selectedEntries.value.length === 0) return;
  if (!profile.value?.name) {
    flash("请先到「个人信息」页填写姓名等基本信息");
    return;
  }
  generating.value = true;
  notice.value = "";
  try {
    const raw = await generateResume(
      loadAIConfig(),
      profile.value,
      displayEntries.value,
      template.value.xml,
      Boolean(photoPreviewUrl.value),
      instructions.value
    );
    aiRawHtml.value = raw;
    aiHtml.value = fillPhoto(raw);
    aiStale.value = false;
    flash("AI 已生成简历，可直接下载 HTML 或 A4 PDF");
  } catch (e) {
    flash(e instanceof Error ? e.message : String(e));
  } finally {
    generating.value = false;
  }
}

/** 预览 HTML：AI 模式用生成结果，经典模式用确定性渲染器 */
const previewHtml = computed(() => {
  if (genMode.value === "ai" && aiHtml.value) return aiHtml.value;
  return renderResumeHtml(
    template.value,
    profile.value ?? { name: "" },
    displayEntries.value,
    photoPreviewUrl.value
  );
});

const notice = ref("");

function flash(text: string): void {
  notice.value = text;
  setTimeout(() => (notice.value = ""), 2500);
}

/** AI 输出若不是完整文档则补外壳，保证预览和两种导出一致。 */
function ensureDocument(html: string): string {
  if (/<html[\s>]/i.test(html)) return html;
  return `<!DOCTYPE html>
<html lang="zh-CN">
<head><meta charset="utf-8"/></head>
<body style="margin:0;background:#fff;">${html}</body>
</html>`;
}

/** HTML 与 PDF 共用同一份导出文档，照片统一内嵌，避免两种结果不一致。 */
async function buildExportDocument(): Promise<string> {
  let embeddedPhoto: string | undefined;
  if (profile.value?.photo) {
    embeddedPhoto = await readAttachmentDataUri(profile.value.photo);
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
  return `简历-${template.value.name}-${profile.value?.name || "未命名"}`;
}

async function downloadResume(): Promise<void> {
  try {
    const document = await buildExportDocument();
    downloadText(`${exportBaseName()}.html`, document, "text/html;charset=utf-8");
    flash("HTML 简历已下载，照片已内嵌");
  } catch (error) {
    flash(`导出失败：${error instanceof Error ? error.message : String(error)}`);
  }
}

const exportingPdf = ref(false);

async function downloadResumePdf(): Promise<void> {
  if (exportingPdf.value) return;
  exportingPdf.value = true;
  try {
    const document = await buildExportDocument();
    await exportResumePdf(`${exportBaseName()}.pdf`, document);
    flash("A4 PDF 简历已下载");
  } catch (error) {
    flash(`PDF 导出失败：${error instanceof Error ? error.message : String(error)}`);
  } finally {
    exportingPdf.value = false;
  }
}

/** 下载当前模板 XML 原文：内置模板可作为自定义起点 */
function downloadTemplate(): void {
  downloadText(`模板-${template.value.name}.xml`, template.value.xml, "application/xml");
  flash("模板已下载，可修改后重新上传");
}

// ---------- 上传自定义模板（.xml） ----------

const templateInput = ref<HTMLInputElement | null>(null);

function pickTemplate(): void {
  templateInput.value?.click();
}

/** 读取上传的 .xml 文件，校验结构后纳入自定义模板列表 */
async function onTemplatePicked(event: Event): Promise<void> {
  const inputEl = event.target as HTMLInputElement;
  const file = inputEl.files?.[0];
  inputEl.value = "";
  if (!file) return;
  const xml = await file.text();
  const id = `custom-${Date.now().toString(36)}`;
  const result = templateFromXml(id, xml);
  if (typeof result === "string") {
    flash(result);
    return;
  }
  // 文件名优先于 meta name（用户改文件名更方便管理）
  result.name = file.name.replace(/\.xml$/i, "") || result.name;
  customTemplates.value = [...customTemplates.value, result];
  saveCustomTemplates(customTemplates.value);
  selectedId.value = result.id;
  flash(`模板「${result.name}」已导入`);
}
</script>

<template>
  <div class="panel resume-panel">
    <div class="resume-grid">
      <!-- 左列：模板 + 条目勾选 -->
      <div class="resume-left">
        <div class="field">
          <label>模板</label>
          <select v-model="selectedId">
            <option v-for="t in templates" :key="t.id" :value="t.id">
              {{ t.name }}{{ t.builtin ? "" : "（自定义）" }}
            </option>
          </select>
          <p class="notice">{{ template.description }}</p>
          <div class="attachment-actions">
            <button type="button" class="secondary" @click="pickTemplate">上传模板</button>
            <button type="button" class="secondary" @click="downloadTemplate">下载模板</button>
            <!-- 隐藏的原生文件选择框：上传自定义 XML 模板 -->
            <input
              ref="templateInput"
              type="file"
              accept=".xml,text/xml,application/xml"
              class="hidden-input"
              @change="onTemplatePicked"
            />
          </div>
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
            {{ genMode === "ai" ? "AI 生成" : "经典渲染" }}{{ aiStale && genMode === "ai" ? "（内容已变化，请重新生成）" : "" }}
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
              {{ generating ? "生成中…" : aiHtml ? "重新生成" : "AI 生成简历" }}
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
            <button type="button" class="secondary" :disabled="exportingPdf" @click="downloadResume">
              下载 .html
            </button>
            <button type="button" class="primary" :disabled="exportingPdf" @click="downloadResumePdf">
              {{ exportingPdf ? "PDF 生成中…" : "下载 .pdf" }}
            </button>
          </div>
        </div>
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
        <!-- 渲染预览：模板输出的内联样式 HTML，与下载文件所见一致 -->
        <div class="resume-preview" v-html="previewHtml"></div>
        <p v-if="notice" class="notice">{{ notice }}</p>
      </div>
    </div>
  </div>
</template>
