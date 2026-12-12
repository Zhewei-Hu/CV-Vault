<script setup lang="ts">
// 一条主流程：输入通知 → AI 匹配档案并写申请书 → 下载真实材料 ZIP。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { backendMode, type BackendMode } from "../services/data";
import {
  generateMaterials,
  loadAIConfig,
  type MaterialsResult
} from "../services/ai";
import { downloadBytes } from "../utils/download";

const mode = ref<BackendMode>("mock");
const noticeText = ref("");
const result = ref<MaterialsResult | null>(null);
const loading = ref(false);
const notice = ref("");
const noticeKind = ref<"success" | "error" | "info">("info");
const generationProgress = ref(0);
const generationStage = ref("");
const generationProgressDisplay = computed(() => Math.floor(generationProgress.value));
let generationTimer: number | undefined;
let generationStartedAt = 0;

onMounted(async () => {
  mode.value = await backendMode();
});

function updateGenerationStage(progress: number): void {
  if (progress < 18) generationStage.value = "正在准备通知、个人信息与成果档案";
  else if (progress < 30) generationStage.value = "正在连接 AI 服务";
  else if (progress < 100) generationStage.value = "AI 正在分析需求、撰写申请书并核对材料";
  else generationStage.value = "申请书与材料包已生成";
}

function stopGenerationTimer(): void {
  if (generationTimer !== undefined) window.clearInterval(generationTimer);
  generationTimer = undefined;
}

/** 从 0 平滑推进到 90%；真实成功后由完成动画补足到 100%。 */
function startGenerationTimer(): void {
  stopGenerationTimer();
  generationStartedAt = performance.now();
  generationTimer = window.setInterval(() => {
    const elapsed = performance.now() - generationStartedAt;
    const next = Math.min(90, 90 * (1 - Math.exp(-elapsed / 15000)));
    if (next > generationProgress.value) {
      generationProgress.value = next;
      updateGenerationStage(next);
    }
  }, 100);
}

/** 即使 AI 很快返回，也会从当前值平滑过渡至 100%，不突然跳满。 */
function completeGenerationProgress(): void {
  stopGenerationTimer();
  const initialProgress = generationProgress.value;
  const startedAt = performance.now();
  generationStage.value = "正在整理生成结果";
  generationTimer = window.setInterval(() => {
    const ratio = Math.min(1, (performance.now() - startedAt) / 450);
    const eased = 1 - Math.pow(1 - ratio, 2);
    generationProgress.value = initialProgress + (100 - initialProgress) * eased;
    if (ratio === 1) {
      generationProgress.value = 100;
      updateGenerationStage(100);
      stopGenerationTimer();
    }
  }, 30);
}

onUnmounted(stopGenerationTimer);

const readyCount = computed(
  () => result.value?.materials.filter((item) => item.status === "ready").length ?? 0
);

async function onGenerate(): Promise<void> {
  const requestText = noticeText.value.trim();
  if (loading.value || !requestText) return;
  loading.value = true;
  notice.value = "";
  noticeKind.value = "info";
  // 只有用户主动开始新一轮生成时才清空上一轮结果。
  result.value = null;
  generationProgress.value = 0;
  updateGenerationStage(generationProgress.value);
  startGenerationTimer();
  try {
    const generated = await generateMaterials(loadAIConfig(), requestText);
    result.value = generated;
    completeGenerationProgress();
    noticeKind.value = "success";
    notice.value = "生成成功：申请书、材料 ZIP 和缺项清单已就绪";
  } catch (e) {
    stopGenerationTimer();
    generationProgress.value = 0;
    generationStage.value = "";
    noticeKind.value = "error";
    notice.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

async function downloadPackage(): Promise<void> {
  if (!result.value) return;
  try {
    await downloadBytes(result.value.packageName, result.value.packageData, "application/zip");
    noticeKind.value = "success";
    notice.value = "操作成功：材料 ZIP 已开始下载或已打开系统分享";
  } catch (e) {
    noticeKind.value = "error";
    notice.value = `下载失败：${e instanceof Error ? e.message : String(e)}`;
  }
}

async function copyApplication(): Promise<void> {
  if (!result.value) return;
  try {
    await navigator.clipboard.writeText(result.value.application);
    noticeKind.value = "success";
    notice.value = "复制成功：申请书已复制到剪贴板";
  } catch {
    noticeKind.value = "error";
    notice.value = "复制失败，请手动选择申请书文本";
  }
}
</script>

<template>
  <div class="panel materials-panel">
    <p class="notice">
      粘贴奖学金、保研或实习申请通知。系统会匹配已有证明、列出缺项，并把实际文件打包。
    </p>

    <div class="field">
      <label>通知原文 / 需求</label>
      <textarea
        v-model="noticeText"
        placeholder="例如：申请国家奖学金，需要成绩单、竞赛获奖证明、科研成果和志愿服务证明……"
        style="min-height: 140px;"
        :disabled="loading"
      ></textarea>
    </div>

    <div class="attachment-actions">
      <button
        :class="result ? 'secondary' : 'primary'"
        :disabled="loading || mode === 'mock' || !noticeText.trim()"
        @click="onGenerate"
      >
        {{ loading ? "整理与打包中…" : result ? "重新生成" : "生成申请书与材料包" }}
      </button>
      <button v-if="result" class="primary" @click="downloadPackage">下载支撑材料 ZIP</button>
      <button v-if="result" class="secondary" @click="copyApplication">复制申请书</button>
    </div>

    <div
      v-if="loading || result !== null || generationProgress > 0"
      class="generation-progress materials-progress"
      role="progressbar"
      aria-label="申请书与材料包生成进度"
      aria-valuemin="0"
      aria-valuemax="100"
      :aria-valuenow="generationProgressDisplay"
    >
      <div class="progress-meta">
        <span>{{ generationStage }}</span>
        <strong>{{ generationProgressDisplay }}%</strong>
      </div>
      <div class="progress-track">
        <div class="progress-value" :style="{ width: `${generationProgress}%` }"></div>
      </div>
    </div>

    <p
      v-if="notice"
      class="notice material-feedback"
      :class="noticeKind"
      :role="noticeKind === 'error' ? 'alert' : 'status'"
      aria-live="polite"
    >
      <span v-if="noticeKind === 'success'" class="feedback-icon" aria-hidden="true">✓</span>
      {{ notice }}
    </p>

    <p v-if="mode === 'mock'" class="notice error">
      当前为浏览器预览模式，请使用桌面端或服务端模式。
    </p>

    <template v-if="result">
      <section class="result-section">
        <h3>支撑材料（已附 {{ readyCount }} / {{ result.materials.length }}）</h3>
        <ul class="material-list">
          <li v-for="item in result.materials" :key="`${item.name}-${item.entryId}`" class="material-item">
            <div>
              <strong>{{ item.name }}</strong>
              <p v-if="item.note">{{ item.note }}</p>
              <small v-if="item.fileName">支撑材料 / {{ item.fileName }}</small>
            </div>
            <span class="material-status" :class="item.status">
              {{ item.status === "ready" ? "已附" : "缺少" }}
            </span>
          </li>
        </ul>
      </section>

      <section class="result-section">
        <h3>缺少材料清单</h3>
        <p v-if="!result.missing.length" class="notice">无，识别到的材料均已附上。</p>
        <ul v-else class="missing-list">
          <li v-for="item in result.materials.filter((item) => item.status === 'missing')" :key="item.name">
            {{ item.name }}<span v-if="item.note">：{{ item.note }}</span>
          </li>
        </ul>
      </section>

      <section class="result-section">
        <h3>申请书预览</h3>
        <pre class="application-preview">{{ result.application }}</pre>
      </section>
    </template>

  </div>
</template>

<style scoped>
.attachment-actions { align-items: center; flex-wrap: wrap; }
.materials-progress { margin-top: 16px; }
.material-feedback {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 12px;
  border: 1px solid transparent;
  border-radius: 10px;
  line-height: 1.6;
}
.material-feedback.success {
  color: #23735a;
  background: rgba(124, 185, 168, 0.16);
  border-color: rgba(35, 115, 90, 0.24);
}
.material-feedback.error {
  color: var(--danger);
  background: rgba(200, 80, 80, 0.08);
  border-color: rgba(200, 80, 80, 0.2);
}
.feedback-icon {
  display: inline-grid;
  place-items: center;
  flex: 0 0 20px;
  width: 20px;
  height: 20px;
  margin-top: 1px;
  color: #fff;
  background: #3d8b70;
  border-radius: 50%;
  font-size: 12px;
  font-weight: 700;
}
.result-section { margin-top: 24px; }
.result-section h3 { margin-bottom: 12px; }
.material-list { display: grid; gap: 8px; padding: 0; list-style: none; }
.material-item {
  display: flex; align-items: flex-start; justify-content: space-between; gap: 16px;
  padding: 12px 14px; border: 1px solid var(--border); border-radius: 8px;
}
.material-item p { margin: 4px 0 0; color: var(--muted); font-size: 13px; }
.material-item small { display: block; margin-top: 4px; color: var(--muted); }
.material-status { flex-shrink: 0; font-size: 13px; font-weight: 600; }
.material-status.ready { color: #15803d; }
.material-status.missing { color: #b45309; }
.missing-list { color: #92400e; line-height: 1.8; }
.application-preview {
  margin: 0; padding: 18px; border: 1px solid var(--border); border-radius: 8px;
  background: var(--surface, #fff); font: inherit; line-height: 1.8;
  white-space: pre-wrap; word-break: break-word;
}
</style>
