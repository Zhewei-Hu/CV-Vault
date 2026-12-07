<script setup lang="ts">
// AI 助手只负责会话和技能；API 在独立「设置」页维护。
// 智能体在后端运行，function calling 的结果直接入库并锚定到对应消息。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import type { Entry, Skill } from "../types";
import {
  backendMode,
  deleteEntry,
  deleteSkill,
  getAIConfigFile,
  importSkill,
  listEntries,
  listSkills,
  parseDocument,
  parseExcel,
  toggleSkill,
  type BackendMode
} from "../services/data";
import {
  clearChatMessages,
  loadAIConfig,
  loadChatMessages,
  mergeConfig,
  runAgentTurn,
  saveChatMessages,
  stripDraftBlocks,
  type AIConfig,
  type ChatMessage
} from "../services/ai";
import EntryCard from "./entry/EntryCard.vue";

const emit = defineEmits<{
  (e: "saved", count: number): void;
  (e: "open-settings"): void;
}>();

// ---------- 模型配置 ----------
const config = ref<AIConfig>(loadAIConfig());
const showSkills = ref(false);

async function resolveConfig(): Promise<void> {
  try {
    config.value = mergeConfig(config.value, await getAIConfigFile()).config;
  } catch {
    // 配置文件读取失败时沿用本机设置。
  }
}

// ---------- 会话与资料卡锚点 ----------
const messages = ref<ChatMessage[]>([]);
const cardsByIndex = ref<Map<number, Entry[]>>(new Map());
const cardStatus = ref<Map<string, "deleted">>(new Map());
const savedTick = ref<Map<string, boolean>>(new Map());
const cardError = ref("");
const input = ref("");
const loading = ref(false);
const elapsedSeconds = ref(0);
let loadingTimer: number | null = null;
const elapsedLabel = computed(() => {
  const minutes = Math.floor(elapsedSeconds.value / 60);
  const seconds = elapsedSeconds.value % 60;
  return minutes > 0
    ? `${minutes} 分 ${String(seconds).padStart(2, "0")} 秒`
    : `${seconds} 秒`;
});

function clearLoadingTimer(): void {
  if (loadingTimer !== null) {
    window.clearInterval(loadingTimer);
    loadingTimer = null;
  }
}

function startLoading(): void {
  clearLoadingTimer();
  elapsedSeconds.value = 0;
  loading.value = true;
  loadingTimer = window.setInterval(() => {
    elapsedSeconds.value += 1;
  }, 1000);
}

function stopLoading(): void {
  loading.value = false;
  clearLoadingTimer();
}

onUnmounted(clearLoadingTimer);

const errorMsg = ref("");
const mode = ref<BackendMode>("mock");

const GREETING =
  "你好，我是登记助手。直接告诉我你的成果就行，比如" +
  "「我上个月拿了数学建模省一」，我会查证信息后登记入库，" +
  "生成的资料卡可以当场修改，改完就保存。";

function cardKey(msgIndex: number, entry: Entry): string {
  return `${msgIndex}-${entry.id}`;
}

function restoreCards(): void {
  messages.value.forEach((message, index) => {
    if (message.role !== "assistant" || !message.tool_calls) return;
    for (const call of message.tool_calls) {
      if (call.function.name !== "register_entry") continue;
      const toolMessage = messages.value.find(
        (item) => item.role === "tool" && item.tool_call_id === call.id
      );
      if (!toolMessage?.content) continue;
      try {
        const result = JSON.parse(toolMessage.content) as { ok?: boolean; entry?: Entry };
        if (!result.ok || !result.entry?.id) continue;
        const cards = cardsByIndex.value.get(index) ?? [];
        cards.push(result.entry);
        cardsByIndex.value.set(index, cards);
      } catch {
        // 单条历史损坏不影响其他会话。
      }
    }
  });
}

onMounted(async () => {
  mode.value = await backendMode();
  await resolveConfig();
  void refreshSkills();
  const saved = loadChatMessages();
  messages.value = saved.length ? saved : [{ role: "assistant", content: GREETING }];
  restoreCards();
});

watch(messages, (items) => saveChatMessages(items), { deep: true });

function onClearChat(): void {
  clearChatMessages();
  messages.value = [{ role: "assistant", content: GREETING }];
  cardsByIndex.value = new Map();
  cardStatus.value = new Map();
}

async function onSend(): Promise<void> {
  const text = input.value.trim();
  if (!text || loading.value) return;
  input.value = "";
  await sendUserMessage(text);
}

async function sendUserMessage(text: string): Promise<void> {
  if (mode.value === "mock") {
    errorMsg.value = "AI 助手需要桌面模式或服务端模式，请先启动 Rust 后端";
    return;
  }
  errorMsg.value = "";
  messages.value.push({ role: "user", content: text });
  startLoading();
  try {
    const result = await runAgentTurn(config.value, messages.value, await listEntries());
    messages.value = result.history;
    for (const { anchorIndex, entries } of result.entriesByAnchor) {
      cardsByIndex.value.set(anchorIndex, entries);
    }
    const added = result.entriesByAnchor.reduce((count, item) => count + item.entries.length, 0);
    if (added) emit("saved", added);
  } catch (error) {
    errorMsg.value = String(error);
  } finally {
    stopLoading();
  }
}

function onCardSaved(msgIndex: number, entry: Entry): void {
  const cards = cardsByIndex.value.get(msgIndex) ?? [];
  const index = cards.findIndex((item) => item.id === entry.id);
  if (index >= 0) cards[index] = entry;
  cardsByIndex.value.set(msgIndex, cards);
  const key = cardKey(msgIndex, entry);
  savedTick.value.set(key, true);
  setTimeout(() => savedTick.value.set(key, false), 1500);
  emit("saved", 1);
}

async function onCardDeleted(msgIndex: number, entry: Entry): Promise<void> {
  try {
    await deleteEntry(entry.id);
    cardStatus.value.set(cardKey(msgIndex, entry), "deleted");
    emit("saved", 1);
  } catch (error) {
    cardError.value = String(error);
  }
}

function isVisible(message: ChatMessage): boolean {
  return message.role !== "tool" && !(message.role === "assistant" && !message.content);
}

function displayText(message: ChatMessage): string {
  return message.role === "assistant" && message.content
    ? stripDraftBlocks(message.content)
    : message.content ?? "";
}

// ---------- 文件与邮件输入 ----------
const fileInput = ref<HTMLInputElement | null>(null);
const importingFile = ref(false);
const SPREADSHEET_EXTENSIONS = new Set(["xlsx", "xls", "ods", "csv"]);

async function onFilePicked(event: Event): Promise<void> {
  const inputEl = event.target as HTMLInputElement;
  const file = inputEl.files?.[0];
  inputEl.value = "";
  if (!file || loading.value) return;
  importingFile.value = true;
  errorMsg.value = "";
  try {
    const extension = file.name.split(".").pop()?.toLowerCase() ?? "";
    if (SPREADSHEET_EXTENSIONS.has(extension)) {
      const grid = await parseExcel(file);
      const table = grid.slice(0, 200).map((row) => row.join(" | ")).join("\n");
      await sendUserMessage(
        `以下是文件「${file.name}」中的成绩表（每行一条记录，「|」分隔各列）。` +
          "请优先提取或计算加权平均分、GPA、专业排名等汇总指标，归 course 类别登记；" +
          "成绩与学分用于理解我的优势科目并写入个人侧写，不要逐门登记单科成绩。" +
          "如果表格只有单科明细且无法可靠计算汇总指标，请告诉我缺少什么；开始时间用学期信息推断：\n" +
          table
      );
    } else {
      const text = await parseDocument(file);
      await sendUserMessage(
        `以下是从文件「${file.name}」提取的正文。请提取与我有关的成果、考试、竞赛、日期、级别和证明信息，` +
          "按系统分类登记为可直接修改的资料卡；不要编造文档中没有的分数或荣誉。" +
          "这份上传内容仅供你阅读，不代表证明文件已经入库：\n" +
          text
      );
    }
  } catch (error) {
    errorMsg.value = String(error);
  } finally {
    importingFile.value = false;
  }
}

const showEmailBox = ref(false);
const emailText = ref("");

async function onSubmitEmail(): Promise<void> {
  const text = emailText.value.trim();
  if (!text || loading.value) return;
  emailText.value = "";
  showEmailBox.value = false;
  await sendUserMessage(
    "这是一封与我相关的邮件原文（成绩通知 / 获奖通知等），请提取成果登记入库。" +
      "课程成绩默认只登记加权平均分、GPA、排名等汇总指标，不逐门登记：\n" +
      text
  );
}

// ---------- Skill 管理 ----------
const skills = ref<Skill[]>([]);
const skillInput = ref<HTMLInputElement | null>(null);
const skillMsg = ref("");

async function refreshSkills(): Promise<void> {
  try {
    skills.value = await listSkills();
  } catch {
    skills.value = [];
  }
}

async function onSkillPicked(event: Event): Promise<void> {
  const inputEl = event.target as HTMLInputElement;
  const file = inputEl.files?.[0];
  inputEl.value = "";
  if (!file) return;
  try {
    const name = await importSkill(await file.text());
    skillMsg.value = `已导入技能「${name}」`;
    await refreshSkills();
  } catch (error) {
    skillMsg.value = String(error);
  }
}

async function onToggleSkill(skill: Skill): Promise<void> {
  try {
    await toggleSkill(skill.name, skill.enabled);
  } catch (error) {
    skill.enabled = !skill.enabled;
    skillMsg.value = String(error);
  }
}

async function onDeleteSkill(skill: Skill): Promise<void> {
  try {
    await deleteSkill(skill.name);
    skills.value = skills.value.filter((item) => item.name !== skill.name);
  } catch (error) {
    skillMsg.value = String(error);
  }
}
</script>

<template>
  <div class="panel ai-panel">
    <div class="ai-settings-toggle">
      <button class="link-btn" @click="emit('open-settings')">接口设置</button>
      <button class="link-btn" @click="showSkills = !showSkills">
        {{ showSkills ? "收起技能管理" : "技能管理" }}
      </button>
      <button class="link-btn danger" @click="onClearChat">清空对话</button>
      <span v-if="!config.apiKey" class="notice">请先在「设置」中填写 API Key</span>
    </div>

    <div v-if="showSkills" class="ai-settings">
      <div class="skills-block">
        <div class="skills-head">
          <span class="skills-title">AI 技能（Skill）</span>
          <button class="link-btn" @click="skillInput?.click()">导入 Skill</button>
        </div>
        <p v-if="skills.length === 0" class="notice">暂无技能，可导入提示词与领域知识扩展包。</p>
        <div v-for="skill in skills" :key="skill.name" class="skill-row">
          <label class="skill-toggle">
            <input v-model="skill.enabled" type="checkbox" @change="onToggleSkill(skill)" />
            <span class="skill-name">{{ skill.name }}</span>
          </label>
          <span class="skill-desc">{{ skill.description || "（无描述）" }}</span>
          <button class="link-btn danger" @click="onDeleteSkill(skill)">删除</button>
        </div>
        <p v-if="skillMsg" class="notice">{{ skillMsg }}</p>
      </div>
    </div>

    <div class="chat-area">
      <template v-for="(message, index) in messages" :key="index">
        <div v-if="isVisible(message)" class="msg" :class="message.role">
          <div class="bubble">{{ displayText(message) }}</div>
        </div>
        <EntryCard
          v-for="entry in cardsByIndex.get(index) ?? []"
          :key="entry.id"
          :entry="entry"
          :deleted="cardStatus.get(cardKey(index, entry)) === 'deleted'"
          :saved="savedTick.get(cardKey(index, entry)) ?? false"
          @saved="onCardSaved(index, $event)"
          @delete="onCardDeleted(index, $event)"
          @error="cardError = $event"
        />
      </template>
      <div v-if="loading" class="msg assistant">
        <div class="bubble loading" role="status">
          {{ config.enableWebSearch ? "正在检索并生成回复" : "正在生成回复" }}…
          已等待 {{ elapsedLabel }}
        </div>
      </div>
    </div>

    <div v-if="showEmailBox" class="email-box">
      <p class="notice">粘贴成绩、获奖或证书通知邮件，AI 会提取成果并登记。</p>
      <textarea v-model="emailText" placeholder="把邮件正文粘贴到这里"></textarea>
      <div class="actions">
        <button class="primary" :disabled="loading || mode === 'mock'" @click="onSubmitEmail">
          提交给 AI 登记
        </button>
        <button class="link-btn" @click="showEmailBox = false">取消</button>
      </div>
    </div>

    <div class="chat-input">
      <textarea
        v-model="input"
        :placeholder="mode !== 'mock' ? '描述你的成果，回车发送（Shift+回车换行）' : 'AI 助手需要桌面模式或服务端模式'"
        :disabled="mode === 'mock'"
        @keydown.enter.exact.prevent="onSend"
      ></textarea>
      <div class="chat-buttons">
        <button class="primary" :disabled="loading || mode === 'mock'" @click="onSend">发送</button>
        <button
          class="secondary"
          :disabled="loading || importingFile || mode === 'mock'"
          @click="fileInput?.click()"
        >
          {{ importingFile ? "解析中…" : "导入文件" }}
        </button>
        <button class="secondary" :disabled="loading || importingFile || mode === 'mock'" @click="showEmailBox = !showEmailBox">
          粘贴邮件
        </button>
      </div>
      <input
        ref="fileInput"
        type="file"
        accept=".pdf,.docx,.txt,.md,.xlsx,.xls,.ods,.csv"
        class="hidden-input"
        @change="onFilePicked"
      />
      <input ref="skillInput" type="file" accept=".json" class="hidden-input" @change="onSkillPicked" />
    </div>

    <p v-if="cardError" class="notice error">{{ cardError }}</p>
    <p v-if="mode === 'mock'" class="notice error">当前是浏览器降级预览，AI 与附件上传需要 Rust 后端。</p>
    <p v-if="errorMsg" class="notice error">{{ errorMsg }}</p>
  </div>
</template>
