<script setup lang="ts">
// 支撑材料选择器：只展示文件名，不暴露或要求编辑本机绝对路径。
// 空文件允许上传；没有材料时也可保存成果，之后再补。
import { onMounted, ref } from "vue";
import { backendMode, uploadAttachment } from "../../services/data";

const props = defineProps<{
  disabled?: boolean;
  accept?: string;
}>();
const model = defineModel<string | undefined>({ default: "" });
const emit = defineEmits<{ (e: "applied"): void; (e: "error", message: string): void }>();

const input = ref<HTMLInputElement | null>(null);
const uploading = ref(false);
const canUpload = ref(false);
const error = ref("");

onMounted(async () => {
  canUpload.value = (await backendMode()) !== "mock";
});

function fileName(path: string | undefined): string {
  if (!path) return "";
  if (path.startsWith("data:")) return "内嵌材料";
  return path.split(/[\\/]/).pop() ?? "已附加材料";
}

async function onPicked(event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  const file = target.files?.[0];
  target.value = "";
  if (!file) return;
  uploading.value = true;
  error.value = "";
  try {
    // 不拦截 file.size === 0：空材料也是可迁移的占位文件。
    model.value = await uploadAttachment(file);
    emit("applied");
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    emit("error", error.value);
  } finally {
    uploading.value = false;
  }
}

function clear(): void {
  model.value = "";
  error.value = "";
  emit("applied");
}
</script>

<template>
  <div class="attachment-picker">
    <div>
      <span class="material-state" :class="{ pending: !model }">
        {{ model ? `已附加：${fileName(model)}` : "暂无材料，可先保存，后续再补" }}
      </span>
      <span v-if="error" class="material-error">{{ error }}</span>
    </div>
    <div class="material-actions">
      <button
        type="button"
        class="secondary"
        :disabled="disabled || uploading || !canUpload"
        @click="input?.click()"
      >
        {{ uploading ? "上传中…" : model ? "更换材料" : "选择材料" }}
      </button>
      <button v-if="model" type="button" class="link-btn danger" :disabled="uploading" @click="clear">
        移除材料
      </button>
    </div>
    <input
      ref="input"
      type="file"
      class="hidden-input"
      :accept="props.accept"
      @change="onPicked"
    />
  </div>
</template>

<style scoped>
.attachment-picker { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
.material-state { color: var(--muted); font-size: 12px; overflow-wrap: anywhere; }
.material-state.pending { color: #64748b; }
.material-error { display: block; color: var(--danger); font-size: 12px; margin-top: 4px; }
.material-actions { display: flex; align-items: center; gap: 10px; flex-shrink: 0; }
</style>
