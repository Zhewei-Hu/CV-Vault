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

const activeFilterLabel = computed(
  () => filterOptions.find((option) => option.value === activeFilter.value)?.label ?? "全部"
);

function resetFilters(): void {
  keyword.value = "";
  activeFilter.value = "all";
}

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
      <input
        v-model="keyword"
        type="search"
        class="search-input"
        aria-label="搜索时间线"
        placeholder="搜索标题、描述或标签…"
      />
    </div>

    <div v-if="props.entries.length === 0" class="empty">
      还没有记录，请先录入成果
    </div>

    <div
      v-else-if="filtered.length === 0"
      class="empty search-empty"
      role="status"
      aria-live="polite"
    >
      <strong class="empty-title">未找到匹配的成果</strong>
      <p v-if="keyword.trim()">
        没有找到与“{{ keyword.trim() }}”匹配的记录
        <template v-if="activeFilter !== 'all'">（当前分类：{{ activeFilterLabel }}）</template>。
      </p>
      <p v-else>“{{ activeFilterLabel }}”分类下暂无记录。</p>
      <p class="search-empty-hint">可以尝试其他关键词，或清除搜索和分类筛选。</p>
      <button type="button" class="secondary" @click="resetFilters">
        清除搜索与筛选
      </button>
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
