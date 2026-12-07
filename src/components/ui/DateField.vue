<script setup lang="ts">
// 统一日期入口：点击输入框打开系统日历，不要求手输 YYYY-MM-DD。
// Tab / Escape 保留键盘可访问性；Enter / 空格同样打开日历。
import { ref } from "vue";

defineProps<{
  label: string;
  type?: "date" | "month";
  required?: boolean;
  disabled?: boolean;
}>();
const model = defineModel<string | undefined>({ default: "" });
const emit = defineEmits<{ (e: "change", value: string): void }>();
const input = ref<HTMLInputElement | null>(null);

function openCalendar(): void {
  input.value?.showPicker?.();
}

function onKeydown(event: KeyboardEvent): void {
  if (["Tab", "Escape"].includes(event.key)) return;
  event.preventDefault();
  if (event.key === "Enter" || event.key === " ") openCalendar();
}
</script>

<template>
  <div class="field date-field">
    <label>{{ label }}{{ required ? " *" : "" }}</label>
    <input
      ref="input"
      v-model="model"
      :type="type ?? 'date'"
      :required="required"
      :disabled="disabled"
      inputmode="none"
      :aria-label="`${label}，点击打开日历`"
      @click="openCalendar"
      @keydown="onKeydown"
      @change="emit('change', model ?? '')"
      @paste.prevent
    />
  </div>
</template>

<style scoped>
.date-field { min-width: 150px; }
input { cursor: pointer; }
</style>
