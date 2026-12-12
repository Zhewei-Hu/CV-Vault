<script setup lang="ts">
// 设置页：以普通表单管理 AI 配置；JSON 仅作为前后端传输格式，不要求用户接触。
import { computed, onMounted, ref } from "vue";
import { API_BASE_URL } from "../services/api";
import {
  backendMode,
  getAIConfigFile,
  saveAIConfigFile,
  type BackendMode
} from "../services/data";
import {
  loadAIConfig,
  mergeConfig,
  saveAIConfig,
  type AIConfig
} from "../services/ai";

const config = ref<AIConfig>(loadAIConfig());
// 使用文本输入态，确保留空时得到 undefined，而不是 0 或空字符串被当成数值发送。
const temperatureInput = ref(config.value.temperature?.toString() ?? "");
const mode = ref<BackendMode>("mock");
const loading = ref(true);
const saving = ref(false);
const showKey = ref(false);
const message = ref("");
const errorMessage = ref("");

const props = defineProps<{
  accountId: string;
  lastSyncAt: string;
  syncing: boolean;
}>();
const emit = defineEmits<{ (e: "sync"): void }>();

const serverAddress = computed(() => API_BASE_URL || window.location.origin);
const syncTimeText = computed(() => {
  if (!props.lastSyncAt) return "尚未同步";
  const date = new Date(props.lastSyncAt);
  return Number.isNaN(date.getTime()) ? props.lastSyncAt : date.toLocaleString();
});

onMounted(async () => {
  try {
    mode.value = await backendMode();
    config.value = mergeConfig(config.value, await getAIConfigFile()).config;
    temperatureInput.value = config.value.temperature?.toString() ?? "";
  } catch (error) {
    errorMessage.value = `读取配置失败：${String(error)}`;
  } finally {
    loading.value = false;
  }
});

/** 桌面与服务端统一写入后端配置；纯浏览器预览仅保存到本机 localStorage。 */
async function onSave(): Promise<void> {
  if (loading.value || saving.value) return;
  message.value = "";
  errorMessage.value = "";
  config.value.baseUrl = config.value.baseUrl.trim();
  config.value.apiKey = config.value.apiKey.trim();
  config.value.model = config.value.model.trim();
  if (!config.value.baseUrl || !config.value.apiKey || !config.value.model) {
    errorMessage.value = "请完整填写接口地址、模型和 API Key";
    return;
  }
  const rawTemperature = temperatureInput.value.trim();
  const temperature = rawTemperature ? Number(rawTemperature) : undefined;
  if (temperature !== undefined && !Number.isFinite(temperature)) {
    errorMessage.value = "温度参数必须是有效数字，或者留空使用模型默认值";
    return;
  }
  config.value.temperature = temperature;
  saving.value = true;
  try {
    if (mode.value === "mock") {
      saveAIConfig(config.value);
    } else {
      const saved = await saveAIConfigFile(JSON.stringify(config.value));
      config.value = mergeConfig(config.value, saved).config;
      temperatureInput.value = config.value.temperature?.toString() ?? "";
      saveAIConfig(config.value, true);
    }
    message.value = "设置已保存，AI 登记、简历和申请材料将共用此配置";
  } catch (error) {
    errorMessage.value = `保存失败：${String(error)}`;
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div class="panel settings-panel">
    <h2>设置</h2>
    <p class="notice">配置只保存在当前电脑或服务端，不会写入项目代码和备份文件。</p>

    <section class="sync-card" aria-label="云端关联与同步">
      <div class="sync-card-head">
        <div>
          <h3>云端关联与同步</h3>
          <p class="notice">Web 与 App 使用服务器账号和同一份档案，不需要额外的设备配对码。</p>
        </div>
        <span class="sync-badge">已关联</span>
      </div>
      <dl class="sync-details">
        <div><dt>账号 ID</dt><dd><code :title="props.accountId">{{ props.accountId }}</code></dd></div>
        <div><dt>服务器</dt><dd>{{ serverAddress }}</dd></div>
        <div><dt>最近同步</dt><dd>{{ syncTimeText }}</dd></div>
      </dl>
      <button class="secondary" type="button" :disabled="props.syncing" @click="emit('sync')">
        {{ props.syncing ? "正在同步…" : "立即同步" }}
      </button>
    </section>

    <form class="ai-settings" @submit.prevent="onSave">
      <h3>AI 接口</h3>
      <div class="field">
        <label for="settings-base-url">接口地址（OpenAI 兼容）</label>
        <input
          id="settings-base-url"
          v-model="config.baseUrl"
          :disabled="loading || saving"
          placeholder="https://api.ppio.com/openai/v1"
        />
      </div>
      <div class="field">
        <label for="settings-model">模型 ID</label>
        <input
          id="settings-model"
          v-model="config.model"
          :disabled="loading || saving"
          placeholder="填写模型控制台中可用的模型 ID"
        />
      </div>
      <div class="field">
        <label for="settings-temperature">温度参数（可选）</label>
        <input
          id="settings-temperature"
          v-model="temperatureInput"
          type="text"
          inputmode="decimal"
          :disabled="loading || saving"
          autocomplete="off"
          placeholder="留空使用模型默认值，例如：1"
        />
        <p class="notice">
          留空时请求不发送 temperature；只有模型明确要求固定温度时才需填写，例如 1。
        </p>
      </div>
      <div class="field">
        <label for="settings-api-key">API Key</label>
        <div class="row">
          <input
            id="settings-api-key"
            v-model="config.apiKey"
            :type="showKey ? 'text' : 'password'"
            :disabled="loading || saving"
            autocomplete="off"
            placeholder="粘贴你的 API Key"
          />
          <button class="secondary" type="button" @click="showKey = !showKey">
            {{ showKey ? "隐藏" : "显示" }}
          </button>
        </div>
      </div>
      <div class="field checkbox-field">
        <label>
          <input v-model="config.enableWebSearch" type="checkbox" :disabled="loading || saving" />
          启用联网搜索（仅适用于支持 web_search 的智谱接口；PPIO 请保持关闭）
        </label>
      </div>
      <div class="actions">
        <button class="primary" type="submit" :disabled="loading || saving">
          {{ saving ? "保存中…" : "保存设置" }}
        </button>
      </div>
      <p v-if="message" class="notice">{{ message }}</p>
      <p v-if="errorMessage" class="notice error">{{ errorMessage }}</p>
    </form>
  </div>
</template>

<style scoped>
.sync-card {
  margin: 20px 0;
  padding: 18px 20px;
  background: rgba(133, 205, 202, 0.14);
  border: 2px solid rgba(124, 185, 168, 0.24);
  border-radius: 20px;
}
.sync-card-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
.sync-card h3 { margin: 0 0 4px; }
.sync-badge { flex-shrink: 0; padding: 2px 10px; color: #397563; background: rgba(124,185,168,.2); border-radius: 999px; font-size: 12px; font-weight: 600; }
.sync-details { display: grid; gap: 8px; margin: 16px 0; }
.sync-details > div { display: grid; grid-template-columns: 88px minmax(0, 1fr); gap: 12px; }
.sync-details dt { color: var(--muted); font-size: 13px; }
.sync-details dd { margin: 0; overflow-wrap: anywhere; font-size: 13px; }
.sync-details code { color: var(--primary-strong); font-family: ui-monospace, monospace; font-size: 12px; }
@media (max-width: 640px) {
  .sync-card { padding: 16px; }
  .sync-details > div { grid-template-columns: 1fr; gap: 2px; }
}
</style>
