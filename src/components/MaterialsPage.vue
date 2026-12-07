<script setup lang="ts">
// 一条主流程：输入通知 → AI 匹配档案并写申请书 → 下载真实材料 ZIP。
import { computed, onMounted, ref } from "vue";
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

onMounted(async () => {
  mode.value = await backendMode();
});

const readyCount = computed(
  () => result.value?.materials.filter((item) => item.status === "ready").length ?? 0
);

async function onGenerate(): Promise<void> {
  if (loading.value || !noticeText.value.trim()) return;
  loading.value = true;
  notice.value = "";
  try {
    result.value = await generateMaterials(loadAIConfig(), noticeText.value);
    notice.value = "已生成申请书、材料 ZIP 和缺项清单";
  } catch (e) {
    notice.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

function downloadPackage(): void {
  if (!result.value) return;
  downloadBytes(result.value.packageName, result.value.packageData, "application/zip");
  notice.value = "材料包已下载，内含证明材料、申请书和缺项清单";
}

async function copyApplication(): Promise<void> {
  if (!result.value) return;
  try {
    await navigator.clipboard.writeText(result.value.application);
    notice.value = "申请书已复制";
  } catch {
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

    <p v-if="notice" class="notice">{{ notice }}</p>
  </div>
</template>

<style scoped>
.attachment-actions { align-items: center; flex-wrap: wrap; }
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
