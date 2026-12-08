// 简历证件照统一处理：读取原图尺寸，按一寸照 25:35 居中裁剪并输出 295 × 413 JPEG。
// 上传和简历渲染共用此模块，确保保存到简历中的不是未经处理的原图。

export const RESUME_PHOTO_WIDTH = 295;
export const RESUME_PHOTO_HEIGHT = 413;
export const RESUME_PHOTO_RATIO = RESUME_PHOTO_WIDTH / RESUME_PHOTO_HEIGHT;

export interface PortraitCropResult {
  dataUri: string;
  blob: Blob;
  originalWidth: number;
  originalHeight: number;
  /** 原图比例不是一寸照 25:35，已裁剪掉两侧或上下多余部分 */
  cropped: boolean;
  /** 原图像素尺寸不是 295 × 413，已缩放 */
  resized: boolean;
}

export interface PortraitFileResult extends PortraitCropResult {
  file: File;
}

function readBlobAsDataUri(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") resolve(reader.result);
      else reject(new Error("读取图片失败，请重新选择"));
    };
    reader.onerror = () => reject(new Error("读取图片失败，请重新选择"));
    reader.readAsDataURL(blob);
  });
}

function loadImage(source: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () =>
      reject(new Error("无法读取图片尺寸，请选择有效的 JPG、PNG 或 WebP 图片"));
    image.src = source;
  });
}

function canvasToBlob(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => {
        if (blob) resolve(blob);
        else reject(new Error("证件照裁剪失败，请重新选择图片"));
      },
      "image/jpeg",
      0.92
    );
  });
}

/** 将 data URI 图片规范为一寸 295 × 413（约 300dpi）；透明背景统一填白。 */
export async function normalizePortrait(source: string): Promise<PortraitCropResult> {
  const image = await loadImage(source);
  const originalWidth = image.naturalWidth;
  const originalHeight = image.naturalHeight;
  if (!originalWidth || !originalHeight) {
    throw new Error("无法读取有效的图片尺寸，请重新选择图片");
  }

  const originalRatio = originalWidth / originalHeight;
  const cropped = Math.abs(originalRatio - RESUME_PHOTO_RATIO) > 0.001;
  let sourceX = 0;
  let sourceY = 0;
  let sourceWidth = originalWidth;
  let sourceHeight = originalHeight;

  if (cropped && originalRatio > RESUME_PHOTO_RATIO) {
    // 原图偏宽：保留纵向内容，居中裁掉左右两侧。
    sourceWidth = Math.max(1, Math.round(originalHeight * RESUME_PHOTO_RATIO));
    sourceX = Math.round((originalWidth - sourceWidth) / 2);
  } else if (cropped) {
    // 原图偏高：保留横向内容，居中裁掉上下多余部分。
    sourceHeight = Math.max(1, Math.round(originalWidth / RESUME_PHOTO_RATIO));
    sourceY = Math.round((originalHeight - sourceHeight) / 2);
  }

  const canvas = document.createElement("canvas");
  canvas.width = RESUME_PHOTO_WIDTH;
  canvas.height = RESUME_PHOTO_HEIGHT;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("当前环境无法处理证件照，请更换浏览器后重试");
  context.fillStyle = "#ffffff";
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.imageSmoothingEnabled = true;
  context.imageSmoothingQuality = "high";
  context.drawImage(
    image,
    sourceX,
    sourceY,
    sourceWidth,
    sourceHeight,
    0,
    0,
    RESUME_PHOTO_WIDTH,
    RESUME_PHOTO_HEIGHT
  );

  const blob = await canvasToBlob(canvas);
  return {
    dataUri: await readBlobAsDataUri(blob),
    blob,
    originalWidth,
    originalHeight,
    cropped,
    resized: originalWidth !== RESUME_PHOTO_WIDTH || originalHeight !== RESUME_PHOTO_HEIGHT
  };
}

/** 上传入口：输出统一尺寸的 JPG 文件和预览 data URI。 */
export async function normalizePortraitFile(file: File): Promise<PortraitFileResult> {
  const result = await normalizePortrait(await readBlobAsDataUri(file));
  const baseName = file.name.replace(/\.[^.]+$/, "") || "证件照";
  return {
    ...result,
    file: new File([result.blob], `${baseName}-295x413.jpg`, { type: "image/jpeg" })
  };
}
