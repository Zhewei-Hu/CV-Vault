<script setup lang="ts">
// 个人信息档案：账号注册后完善学校 / 专业 / 意向，之后可随时修改。
// 证件照使用桌面 asset:// 或服务端附件 URL 直接预览，不经过 base64 转码；
// 上传与移除会立即保存，避免用户以为还要再点一次整表保存。
import { onMounted, ref } from "vue";
import type { Profile } from "../types";
import { PROFILE_FIELDS } from "../types";
import DateField from "./ui/DateField.vue";
import { normalizePortraitFile } from "../utils/portraitPhoto";
import {
  backendMode,
  loadProfile,
  readAttachmentPreviewUrl,
  saveProfile,
  uploadAttachment
} from "../services/data";

const props = defineProps<{
  /** 首次使用为 true：引导文案更强调「先登记才能用完整功能」 */
  onboarding?: boolean;
}>();

const emit = defineEmits<{
  (e: "saved", profile: Profile): void;
}>();

const profile = ref<Profile>({ name: "" });
const notice = ref("");
const saving = ref(false);
const fields = PROFILE_FIELDS;

// ---------- 证件照：直接文件 URL 预览 + 独立状态反馈 ----------

const photoPreview = ref("");
const photoInput = ref<HTMLInputElement | null>(null);
const photoUploading = ref(false);
const photoStatus = ref("");
const photoFailed = ref(false);
const photoWarning = ref(false);

/** 读取持久照片预览；失败必须明确提示，不再静默留下一个破图。 */
async function loadPhotoPreview(path: string | undefined): Promise<void> {
  photoFailed.value = false;
  photoWarning.value = false;
  photoStatus.value = "";
  if (!path) {
    photoPreview.value = "";
    return;
  }
  try {
    photoPreview.value = await readAttachmentPreviewUrl(path);
  } catch (e) {
    photoPreview.value = "";
    photoFailed.value = true;
    photoStatus.value = e instanceof Error ? `照片读取失败：${e.message}` : String(e);
  }
}

onMounted(async () => {
  profile.value = await loadProfile();
  void loadPhotoPreview(profile.value.photo);
});

function pickPhoto(): void {
  notice.value = "";
  photoStatus.value = "";
  photoWarning.value = false;
  photoInput.value?.click();
}

/** 读取原图尺寸并统一裁剪为一寸照 295 × 413，再上传处理后的 JPG。 */
async function onPhotoPicked(event: Event): Promise<void> {
  const inputEl = event.target as HTMLInputElement;
  const file = inputEl.files?.[0];
  inputEl.value = "";
  if (!file) return;
  const supportedType = ["image/jpeg", "image/png", "image/webp"].includes(file.type);
  const supportedExtension = !file.type && /\.(jpe?g|png|webp)$/i.test(file.name);
  if (!supportedType && !supportedExtension) {
    photoFailed.value = true;
    photoStatus.value = "图片格式不支持，请选择 JPG、PNG 或 WebP 图片";
    return;
  }
  if (file.size > 4 * 1024 * 1024) {
    photoFailed.value = true;
    photoStatus.value = "照片超过 4MB，请先压缩后再试";
    return;
  }
  photoUploading.value = true;
  photoFailed.value = false;
  photoWarning.value = false;
  photoStatus.value = "正在读取图片尺寸并处理证件照…";
  try {
    const result = await normalizePortraitFile(file);
    photoStatus.value = "正在上传处理后的一寸证件照（295 × 413）…";
    if ((await backendMode()) === "mock") {
      // 浏览器降级模式直接保存处理后的 data URI，而不是原图。
      profile.value.photo = result.dataUri;
    } else {
      profile.value.photo = await uploadAttachment(result.file);
    }
    await loadPhotoPreview(profile.value.photo);
    await saveProfile(profile.value);
    if (!photoFailed.value) {
      photoWarning.value = result.cropped;
      if (result.cropped) {
        photoStatus.value = `原图 ${result.originalWidth} × ${result.originalHeight}，比例不符合一寸照（25:35）；已居中裁剪为 295 × 413 并保存`;
      } else if (result.resized) {
        photoStatus.value = `原图 ${result.originalWidth} × ${result.originalHeight}，比例符合一寸照（25:35）；已缩放为 295 × 413 并保存`;
      } else {
        photoStatus.value = "图片尺寸符合一寸照建议（295 × 413），已上传并保存";
      }
    }
  } catch (e) {
    photoFailed.value = true;
    photoWarning.value = false;
    photoStatus.value = e instanceof Error ? e.message : String(e);
  } finally {
    photoUploading.value = false;
  }
}

function onPhotoLoad(): void {
  photoFailed.value = false;
  // 不覆盖裁剪比例提示；仅在首次读取已有照片时补充保存状态。
  if (!photoUploading.value && !photoStatus.value) photoStatus.value = "照片已保存";
}

function onPhotoError(): void {
  photoFailed.value = true;
  photoWarning.value = false;
  photoStatus.value = "照片无法显示，请重新上传 JPG、PNG 或 WebP 图片";
}

async function removePhoto(): Promise<void> {
  profile.value.photo = undefined;
  photoPreview.value = "";
  photoFailed.value = false;
  photoWarning.value = false;
  await saveProfile(profile.value);
  photoStatus.value = "照片已移除并保存";
}

/** 保存：姓名是唯一必填；其余字段留空则不落库 */
async function onSave(): Promise<void> {
  if (!profile.value.name.trim()) {
    notice.value = "姓名不能为空";
    return;
  }
  saving.value = true;
  notice.value = "";
  try {
    await saveProfile(profile.value);
    emit("saved", profile.value);
  } catch (e) {
    notice.value = e instanceof Error ? e.message : String(e);
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <form class="panel" @submit.prevent="onSave">
    <p v-if="props.onboarding" class="notice">
      欢迎使用履历保险库。请先完善基本信息——之后生成简历、AI 登记助手都会直接使用这份档案。
    </p>

    <div class="row">
      <template v-for="f in fields" :key="f.key">
        <DateField v-if="f.key === 'birth'" v-model="profile.birth" :label="f.label" type="month" />
        <div v-else class="field profile-field">
          <label>{{ f.label }}{{ f.key === "name" ? " *" : "" }}</label>
          <input
            v-model="profile[f.key]"
            :placeholder="
              f.key === 'intention' ? '保研 / 后端开发 / 考公…' :
              f.key === 'gradeYear' ? '2023级 / 大三' : ''
            "
          />
        </div>
      </template>
    </div>

    <div class="field photo-field">
      <label>证件照（可选，在简历右上角展示；选择后自动裁剪并保存）</label>
      <p id="photo-size-hint" class="photo-size-hint">
        请使用一寸证件照：25mm × 35mm，电子版建议约 295 × 413 像素（300dpi）。
        支持 JPG、PNG、WebP，原图不超过 4MB；比例不符合时会提示并自动居中裁剪，简历只使用处理后的照片。
      </p>
      <div class="photo-row">
        <img
          v-if="photoPreview"
          :src="photoPreview"
          alt="证件照预览"
          class="photo-preview"
          @load="onPhotoLoad"
          @error="onPhotoError"
        />
        <div v-else class="photo-placeholder">暂无照片</div>
        <div class="photo-actions">
          <button
            type="button"
            class="secondary"
            :disabled="photoUploading"
            aria-describedby="photo-size-hint"
            @click="pickPhoto"
          >
            {{ photoUploading ? "上传中…" : photoPreview ? "更换照片" : "上传照片" }}
          </button>
          <button v-if="photoPreview" type="button" class="link-btn danger" @click="removePhoto">
            移除
          </button>
        </div>
      </div>
      <p
        v-if="photoStatus"
        class="photo-status"
        :class="{ error: photoFailed, warning: photoWarning && !photoFailed }"
        :role="photoFailed ? 'alert' : 'status'"
        aria-live="polite"
      >
        {{ photoStatus }}
      </p>
      <input
        ref="photoInput"
        type="file"
        accept="image/jpeg,image/png,image/webp"
        class="hidden-input"
        @change="onPhotoPicked"
      />
    </div>

    <div class="field">
      <label>自我评价 / 个人简介</label>
      <textarea
        v-model="profile.bio"
        placeholder="几句话介绍自己的优势、方向与目标（会放进简历的「个人简介」章节）"
      ></textarea>
    </div>

    <button type="submit" class="primary" :disabled="saving">
      {{ props.onboarding ? "完成登记，开始使用" : "保存个人信息" }}
    </button>
    <p v-if="notice" class="notice error">{{ notice }}</p>
  </form>
</template>

<style scoped>
.row { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
@media (max-width: 640px) { .row { grid-template-columns: 1fr; } }
.photo-row { display: flex; align-items: center; gap: 12px; }
.photo-preview { width: 75px; height: 105px; object-fit: cover; border: 1px solid var(--border); border-radius: 6px; background: #f1f5f9; }
.photo-placeholder { width: 75px; height: 105px; display: grid; place-items: center; border: 1px dashed #cbd5e1; border-radius: 6px; color: #94a3b8; background: #f8fafc; font-size: 11px; }
.photo-actions { display: flex; align-items: center; gap: 10px; }
.photo-size-hint { margin: 4px 0 10px; color: var(--muted); font-size: 12px; line-height: 1.65; }
.photo-status { margin: 7px 0 0; color: #15803d; font-size: 12px; line-height: 1.6; }
.photo-status.warning { color: var(--warn); }
.photo-status.error { color: var(--danger); }
</style>
