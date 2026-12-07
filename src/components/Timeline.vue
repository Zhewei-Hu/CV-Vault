<script setup lang="ts">
// 时间线只负责筛选、搜索和编辑入口；材料文件名不暴露本机路径。
import { computed, ref } from "vue";
import type { Category, Entry } from "../types";
import { CATEGORY_LABELS } from "../types";

const props = defineProps<{ entries: Entry[] }>();
const emit = defineEmits<{
  (e: "edit", entry: Entry): void;
  (e: "remove", id: string): void;
}>();

const activeFilter = ref<Category | "all">("all");
const keyword = ref("");
const filterOptions = [
  { value: "all" as const, label: "全部" },
  ...Object.entries(CATEGORY_LABELS).map(([value, label]) => ({ value: value as Category, label }))
];

const filtered = computed(() => {
  const query = keyword.value.trim().toLowerCase();
  return props.entries
    .filter((entry) => activeFilter.value === "all" || entry.category === activeFilter.value)
    .filter((entry) => {
      if (!query) return true;
      return [entry.title, entry.description ?? "", ...entry.tags]
        .join(" ")
        .toLowerCase()
        .includes(query);
    })
    .sort((a, b) => b.startDate.localeCompare(a.startDate));
});

function formatRange(entry: Entry): string {
  return entry.endDate ? `${entry.startDate} ~ ${entry.endDate}` : entry.startDate;
}

function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? "证明材料";
}
</script>

<template>
  <div>
    <div class="filter-bar">
      <button
        v-for="option in filterOptions"
        :key="option.value"
        class="chip"
        :class="{ active: activeFilter === option.value }"
        @click="activeFilter = option.value"
      >
        {{ option.label }}
      </button>
      <input v-model="keyword" class="search-input" placeholder="搜索标题、描述或标签…" />
    </div>

    <div v-if="filtered.length === 0" class="empty">
      {{ keyword || activeFilter !== "all" ? "没有匹配的记录" : "还没有记录，请先录入成果" }}
    </div>

    <article v-for="entry in filtered" :key="entry.id" class="entry-card">
      <div class="head">
        <h3>{{ entry.title }}</h3>
        <span class="tag category">{{ CATEGORY_LABELS[entry.category] }}</span>
        <span v-if="entry.level" class="tag">{{ entry.level }}</span>
      </div>
      <div class="meta">{{ formatRange(entry) }}</div>
      <div v-if="entry.description" class="desc">{{ entry.description }}</div>
      <div v-if="entry.tags.length" class="meta">
        <span v-for="tag in entry.tags" :key="tag" class="tag">#{{ tag }}</span>
      </div>
      <div v-if="entry.attachmentPath" class="meta">证明材料：{{ fileName(entry.attachmentPath) }}</div>
      <div class="actions">
        <button class="link-btn" @click="emit('edit', entry)">编辑</button>
        <button class="link-btn danger" @click="emit('remove', entry.id)">删除</button>
      </div>
    </article>
  </div>
</template>
