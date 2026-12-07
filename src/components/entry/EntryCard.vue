<script setup lang="ts">
// 智能体资料卡：直接绑定真实数据库记录，修改即保存。
// 将字段编辑、日期和材料交互从 AIChat 拆出，聊天页只负责会话编排。
import { ref, watch } from "vue";
import type { Category, Entry } from "../../types";
import { CATEGORY_LABELS, LEVELS } from "../../types";
import { updateEntry } from "../../services/data";
import DateField from "../ui/DateField.vue";
import AttachmentPicker from "../ui/AttachmentPicker.vue";

const props = defineProps<{ entry: Entry; deleted?: boolean; saved?: boolean }>();
const emit = defineEmits<{
  (e: "saved", entry: Entry): void;
  (e: "delete", entry: Entry): void;
  (e: "error", message: string): void;
}>();

// Entry 是可 JSON 序列化的数据；这样复制可同时解除 Vue 响应式 Proxy，
// 避免 structuredClone 在恢复历史资料卡时抛出 DataCloneError。
function cloneEntry(entry: Entry): Entry {
  return JSON.parse(JSON.stringify(entry)) as Entry;
}

const local = ref<Entry>(cloneEntry(props.entry));
const saving = ref(false);
const validationError = ref("");
const categories = Object.entries(CATEGORY_LABELS) as [Category, string][];

watch(
  () => props.entry,
  (entry) => {
    local.value = cloneEntry(entry);
  }
);

function tagsText(): string {
  return local.value.tags.join(", ");
}

function updateTags(text: string): void {
  local.value.tags = text
    .split(/[,，]/)
    .map((tag) => tag.trim().replace(/^#/, ""))
    .filter(Boolean);
}

async function save(): Promise<void> {
  if (!local.value.title.trim()) {
    validationError.value = "标题不能为空";
    return;
  }
  if (!local.value.startDate) {
    validationError.value = "请用日历选择开始日期";
    return;
  }
  if (local.value.endDate && local.value.endDate < local.value.startDate) {
    validationError.value = "结束日期不能早于开始日期";
    return;
  }
  validationError.value = "";
  saving.value = true;
  try {
    await updateEntry(local.value);
    emit("saved", cloneEntry(local.value));
  } catch (e) {
    emit("error", e instanceof Error ? e.message : String(e));
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div class="draft-card">
    <div v-if="deleted" class="meta">已删除：{{ entry.title }}</div>
    <template v-else>
      <div class="draft-form">
        <div class="draft-row">
          <div class="draft-field">
            <label>类别</label>
            <select v-model="local.category" @change="save">
              <option v-for="[value, label] in categories" :key="value" :value="value">{{ label }}</option>
            </select>
          </div>
          <div class="draft-field grow">
            <label>标题</label>
            <input v-model="local.title" placeholder="成果名称" @change="save" />
          </div>
        </div>
        <div class="draft-row">
          <DateField v-model="local.startDate" label="开始" required @change="save" />
          <DateField v-model="local.endDate" label="结束" @change="save" />
          <div class="draft-field">
            <label>级别</label>
            <select v-model="local.level" @change="save">
              <option value="">（无）</option>
              <option v-for="level in LEVELS" :key="level" :value="level">{{ level }}</option>
            </select>
          </div>
        </div>
        <div class="draft-row">
          <div class="draft-field grow">
            <label>描述</label>
            <input v-model="local.description" placeholder="一句话说明" @change="save" />
          </div>
          <div class="draft-field grow">
            <label>标签</label>
            <input
              :value="tagsText()"
              placeholder="逗号分隔"
              @input="updateTags(($event.target as HTMLInputElement).value)"
              @change="save"
            />
          </div>
        </div>
      </div>
      <AttachmentPicker v-model="local.attachmentPath" :disabled="saving" @applied="save" />
      <div class="actions">
        <span class="notice">{{ saving ? "保存中…" : "改动自动保存" }}</span>
        <button class="link-btn danger" :disabled="saving" @click="emit('delete', local)">删除</button>
        <span v-if="saved" class="notice">已保存 ✓</span>
      </div>
      <p v-if="validationError" class="notice error">{{ validationError }}</p>
    </template>
  </div>
</template>
