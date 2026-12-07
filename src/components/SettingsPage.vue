<script setup lang="ts">
// 设置页：以普通表单管理 AI 配置；JSON 仅作为前后端传输格式，不要求用户接触。
import { onMounted, ref } from "vue";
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
const mode = ref<BackendMode>("mock");
const loading = ref(true);
const saving = ref(false);
const showKey = ref(false);
const message = ref("");
const errorMessage = ref("");

onMounted(async () => {
  try {
    mode.value = await backendMode();
    config.value = mergeConfig(config.value, await getAIConfigFile()).config;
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
  saving.value = true;
  try {
    if (mode.value === "mock") {
      saveAIConfig(config.value);
    } else {
      const saved = await saveAIConfigFile(JSON.stringify(config.value));
      config.value = mergeConfig(config.value, saved).config;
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
