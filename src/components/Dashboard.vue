<script setup lang="ts">
// 首页只保留档案概览、个人侧写和四个核心入口。
import { computed } from "vue";
import type { Category, Entry, Profile } from "../types";
import { CATEGORY_LABELS } from "../types";
import { buildPortrait } from "../utils/portrait";

const props = defineProps<{ entries: Entry[]; profile?: Profile | null }>();
const emit = defineEmits<{
  (e: "navigate", tab: "form" | "ai" | "resume" | "timeline" | "materials"): void;
}>();

const portrait = computed(() => buildPortrait(props.entries, props.profile ?? null));
const total = computed(() => props.entries.length);
const categoryStats = computed(() => {
  const counts = new Map<Category, number>();
  for (const entry of props.entries) {
    counts.set(entry.category, (counts.get(entry.category) ?? 0) + 1);
  }
  return (Object.entries(CATEGORY_LABELS) as [Category, string][]).map(([cat, label]) => ({
    cat,
    label,
    count: counts.get(cat) ?? 0
  }));
});
</script>

<template>
  <div class="panel dashboard">
    <div class="stat-grid">
      <button
        v-for="item in categoryStats"
        :key="item.cat"
        class="stat-card"
        @click="emit('navigate', 'timeline')"
      >
        <div class="stat-count">{{ item.count }}</div>
        <div class="stat-label">{{ item.label }}</div>
      </button>
      <div class="stat-card total">
        <div class="stat-count">{{ total }}</div>
        <div class="stat-label">全部成果</div>
      </div>
    </div>

    <div v-if="total > 0" class="portrait-card">
      <h3>个人侧写</h3>
      <p class="portrait-line">结构：{{ portrait.structure }}；国家级 / 国际级 {{ portrait.topLevel }} 项</p>
      <p class="portrait-line">最近：{{ portrait.recent }}</p>
      <p class="portrait-line">意向：{{ portrait.intention }}</p>
      <p v-if="portrait.gaps.length" class="portrait-line">
        档案缺口：{{ portrait.gaps.join("、") }}（AI 助手会据此建议补充）
      </p>
    </div>

    <div v-else class="empty-state">
      <p>档案还是空的。录入第一条成果，或直接告诉 AI 助手你的经历。</p>
    </div>

    <div class="quick-actions">
      <button class="primary" @click="emit('navigate', 'form')">录入成果</button>
      <button class="secondary" @click="emit('navigate', 'ai')">告诉 AI 助手</button>
      <button class="secondary" @click="emit('navigate', 'resume')">生成简历</button>
      <button class="secondary" @click="emit('navigate', 'materials')">材料与申请</button>
    </div>
  </div>
</template>
