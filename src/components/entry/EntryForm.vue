<script setup lang="ts">
// 手动录入与编辑：日期和材料使用共用控件，提交后交给 App 统一入库。
import { computed, ref, watch } from "vue";
import type { Category, Entry } from "../../types";
import { CATEGORY_LABELS, LEVELS, newEntryId } from "../../types";
import DateField from "../ui/DateField.vue";
import AttachmentPicker from "../ui/AttachmentPicker.vue";

const props = defineProps<{ editing: Entry | null }>();
const emit = defineEmits<{ (e: "submit", entry: Entry): void; (e: "cancel"): void }>();

const category = ref<Category>("competition");
const title = ref("");
const startDate = ref(new Date().toLocaleDateString("sv-SE"));
const endDate = ref("");
const level = ref("");
const description = ref("");
const tagsText = ref("");
const attachmentPath = ref("");
const validationError = ref("");
const isEdit = computed(() => props.editing !== null);
const categories = Object.entries(CATEGORY_LABELS) as [Category, string][];

watch(
  () => props.editing,
  (entry) => {
    if (!entry) return;
    category.value = entry.category;
    title.value = entry.title;
    startDate.value = entry.startDate;
    endDate.value = entry.endDate ?? "";
    level.value = entry.level ?? "";
    description.value = entry.description ?? "";
    tagsText.value = entry.tags.join(", ");
    attachmentPath.value = entry.attachmentPath ?? "";
  },
  { immediate: true }
);

function reset(): void {
  title.value = "";
  startDate.value = new Date().toLocaleDateString("sv-SE");
  endDate.value = "";
  level.value = "";
  description.value = "";
  tagsText.value = "";
  attachmentPath.value = "";
  validationError.value = "";
}

function onSubmit(): void {
  if (!title.value.trim() || !startDate.value) {
    validationError.value = "请填写标题并用日历选择开始日期";
    return;
  }
  if (endDate.value && endDate.value < startDate.value) {
    validationError.value = "结束日期不能早于开始日期";
    return;
  }
  emit("submit", {
    id: props.editing?.id ?? newEntryId(),
    category: category.value,
    title: title.value.trim(),
    startDate: startDate.value,
    endDate: endDate.value || undefined,
    level: level.value || undefined,
    description: description.value.trim() || undefined,
    tags: tagsText.value
      .split(/[,，]/)
      .map((tag) => tag.trim().replace(/^#/, ""))
      .filter(Boolean),
    attachmentPath: attachmentPath.value || undefined,
    extras: props.editing?.extras,
    createdAt: props.editing?.createdAt ?? new Date().toISOString()
  });
  reset();
}
</script>

<template>
  <form class="panel" @submit.prevent="onSubmit">
    <div class="row">
      <div class="field">
        <label>类别 *</label>
        <select v-model="category">
          <option v-for="[value, label] in categories" :key="value" :value="value">{{ label }}</option>
        </select>
      </div>
      <div class="field">
        <label>标题 *</label>
        <input v-model="title" placeholder="例：全国大学生数学建模竞赛 省一" required />
      </div>
    </div>

    <div class="row">
      <DateField v-model="startDate" label="开始时间" required />
      <DateField v-model="endDate" label="结束时间" />
      <div class="field">
        <label>级别</label>
        <select v-model="level">
          <option value="">（无）</option>
          <option v-for="item in LEVELS" :key="item" :value="item">{{ item }}</option>
        </select>
      </div>
    </div>

    <div class="field">
      <label>支撑材料</label>
      <AttachmentPicker v-model="attachmentPath" />
    </div>

    <div class="field">
      <label>描述</label>
      <textarea v-model="description" placeholder="一句话说明成果内容与你承担的角色"></textarea>
    </div>

    <div class="field">
      <label>标签（逗号分隔）</label>
      <input v-model="tagsText" placeholder="保研加分, 科研, 英语" />
    </div>

    <p v-if="validationError" class="notice error">{{ validationError }}</p>
    <button type="submit" class="primary">{{ isEdit ? "保存修改" : "录入成果" }}</button>
    <button v-if="isEdit" type="button" class="secondary cancel-button" @click="emit('cancel')">取消编辑</button>
  </form>
</template>

<style scoped>
.cancel-button { margin-left: 10px; }
</style>
