// 用户上传的 AI 参考模板：DOCX / PDF / 图片 → 压缩页面图 + 可提取文字。
// 内置 XML 模板不经过此模块；参考文件仅用于 AI 生成，不支持经典渲染。
import html2canvas from "html2canvas";
import type { Category } from "../types";
import { CATEGORY_LABELS } from "../types";
import type { ResumeTemplate } from "./types";
import { accountStorageKey } from "../services/accountScope";

const MAX_FILE_BYTES = 20 * 1024 * 1024;
const MAX_REFERENCE_PAGES = 3;
const DB_NAME = "cv-vault-resume-references";
const STORE_NAME = "templates";

type ProgressCallback = (message: string) => void;

function openDatabase(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(accountStorageKey(DB_NAME), 1);
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains(STORE_NAME)) {
        request.result.createObjectStore(STORE_NAME, { keyPath: "id" });
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(new Error("无法打开参考模板存储空间"));
  });
}

async function withStore<T>(
  mode: IDBTransactionMode,
  action: (store: IDBObjectStore) => IDBRequest<T>
): Promise<T> {
  const database = await openDatabase();
  try {
    return await new Promise<T>((resolve, reject) => {
      const transaction = database.transaction(STORE_NAME, mode);
      const request = action(transaction.objectStore(STORE_NAME));
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(new Error("参考模板存储失败，请检查浏览器存储权限"));
    });
  } finally {
    database.close();
  }
}

export async function loadReferenceTemplates(): Promise<ResumeTemplate[]> {
  const templates = await withStore("readonly", (store) => store.getAll() as IDBRequest<ResumeTemplate[]>);
  // 为旧版已上传参考文件补齐布局信息，用户无需重新上传。
  for (const template of templates) {
    const reference = template.reference;
    if (reference && !reference.layoutHint && reference.pageImages[0]) {
      try {
        reference.layoutHint = await analyzeReferenceLayout(reference.pageImages[0]);
        await saveReferenceTemplate(template);
      } catch {
        reference.layoutHint = "";
      }
    }
  }
  return templates.sort(
    (a, b) => (a.reference?.createdAt ?? 0) - (b.reference?.createdAt ?? 0)
  );
}

export async function saveReferenceTemplate(template: ResumeTemplate): Promise<void> {
  await withStore("readwrite", (store) => store.put(template));
}

function readAsDataUri(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("读取参考文件失败"));
    reader.readAsDataURL(blob);
  });
}

export function dataUriToBlob(dataUri: string): Blob {
  const [header, data] = dataUri.split(",", 2);
  if (!header || !data) throw new Error("参考文件内容无效");
  const mime = header.match(/^data:([^;]+)/)?.[1] ?? "application/octet-stream";
  const binary = atob(data);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return new Blob([bytes], { type: mime });
}

function loadImage(source: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("无法读取参考图片"));
    image.src = source;
  });
}

async function imageReference(file: File): Promise<{ images: string[]; text: string; total: number }> {
  const image = await loadImage(await readAsDataUri(file));
  const scale = Math.min(1, 1600 / Math.max(image.naturalWidth, image.naturalHeight));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
  canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
  const context = canvas.getContext("2d");
  if (!context) throw new Error("无法处理参考图片");
  context.fillStyle = "#ffffff";
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return { images: [canvas.toDataURL("image/jpeg", 0.88)], text: "", total: 1 };
}

async function pdfReference(
  file: File,
  onProgress: ProgressCallback
): Promise<{ images: string[]; text: string; total: number }> {
  const [pdfjs, worker] = await Promise.all([
    import("pdfjs-dist"),
    import("pdfjs-dist/build/pdf.worker.min.mjs?url")
  ]);
  pdfjs.GlobalWorkerOptions.workerSrc = worker.default;
  const pdf = await pdfjs.getDocument({ data: new Uint8Array(await file.arrayBuffer()) }).promise;
  try {
    const images: string[] = [];
    const text: string[] = [];
    const count = Math.min(pdf.numPages, MAX_REFERENCE_PAGES);
    for (let pageNumber = 1; pageNumber <= count; pageNumber += 1) {
      onProgress(`正在读取 PDF 第 ${pageNumber}/${pdf.numPages} 页…`);
      const page = await pdf.getPage(pageNumber);
      const initial = page.getViewport({ scale: 1 });
      const viewport = page.getViewport({ scale: Math.min(2, 1200 / initial.width) });
      const canvas = document.createElement("canvas");
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      const context = canvas.getContext("2d");
      if (!context) throw new Error("无法渲染 PDF 参考页");
      context.fillStyle = "#ffffff";
      context.fillRect(0, 0, canvas.width, canvas.height);
      await page.render({ canvasContext: context, viewport }).promise;
      images.push(canvas.toDataURL("image/jpeg", 0.88));
      const content = await page.getTextContent();
      text.push(
        content.items.map((item) => ("str" in item ? item.str : "")).join(" ")
      );
      canvas.width = 0;
      canvas.height = 0;
    }
    return { images, text: text.join("\n").slice(0, 12000), total: pdf.numPages };
  } finally {
    await pdf.destroy();
  }
}

async function waitForImages(document: Document): Promise<void> {
  await Promise.all(
    [...document.images].map(
      (image) =>
        new Promise<void>((resolve) => {
          if (image.complete) resolve();
          else {
            image.addEventListener("load", () => resolve(), { once: true });
            image.addEventListener("error", () => resolve(), { once: true });
          }
        })
    )
  );
  await document.fonts?.ready;
}

async function htmlReferenceImages(html: string): Promise<string[]> {
  const iframe = document.createElement("iframe");
  iframe.setAttribute("aria-hidden", "true");
  iframe.style.cssText =
    "position:fixed;left:-10000px;top:0;width:794px;height:1123px;border:0;visibility:hidden;";
  document.body.appendChild(iframe);
  try {
    const frameDocument = iframe.contentDocument;
    if (!frameDocument) throw new Error("无法建立 Word 预览环境");
    frameDocument.open();
    frameDocument.write(`<!DOCTYPE html><html><head><meta charset="utf-8"><style>
      body{margin:0;padding:40px;width:714px;background:#fff;color:#111;font-family:'Microsoft YaHei','PingFang SC',sans-serif;font-size:14px;line-height:1.6;}
      img{max-width:100%;height:auto;} table{border-collapse:collapse;max-width:100%;} td,th{padding:4px;border:1px solid #bbb;}
    </style></head><body>${html}</body></html>`);
    frameDocument.close();
    await waitForImages(frameDocument);
    const canvas = await html2canvas(frameDocument.body, {
      backgroundColor: "#ffffff",
      scale: 1.5,
      useCORS: true,
      logging: false,
      width: 794,
      windowWidth: 794
    });
    if (!canvas.width || !canvas.height) throw new Error("Word 参考内容为空");
    const pageHeight = Math.floor(canvas.width * (297 / 210));
    const images: string[] = [];
    for (let start = 0; start < canvas.height && images.length < MAX_REFERENCE_PAGES; start += pageHeight) {
      const height = Math.min(pageHeight, canvas.height - start);
      const page = document.createElement("canvas");
      page.width = canvas.width;
      page.height = height;
      const context = page.getContext("2d");
      if (!context) throw new Error("无法生成 Word 参考页");
      context.fillStyle = "#ffffff";
      context.fillRect(0, 0, page.width, page.height);
      context.drawImage(canvas, 0, start, canvas.width, height, 0, 0, canvas.width, height);
      images.push(page.toDataURL("image/jpeg", 0.88));
    }
    return images;
  } finally {
    iframe.remove();
  }
}

async function docxReference(
  file: File,
  onProgress: ProgressCallback
): Promise<{ images: string[]; text: string; total: number }> {
  onProgress("正在解析 Word 文字与基础样式…");
  const mammoth = (await import("mammoth")).default;
  const arrayBuffer = await file.arrayBuffer();
  const [html, text] = await Promise.all([
    mammoth.convertToHtml({ arrayBuffer }, { convertImage: mammoth.images.dataUri }),
    mammoth.extractRawText({ arrayBuffer })
  ]);
  onProgress("正在生成 Word 参考页面图…");
  const images = await htmlReferenceImages(html.value);
  return { images, text: text.value.slice(0, 12000), total: images.length };
}

/** 从参考页提取显式布局线索，尤其防止全高侧栏被模型改成顶部色块。 */
async function analyzeReferenceLayout(source: string): Promise<string> {
  const image = await loadImage(source);
  const canvas = document.createElement("canvas");
  canvas.width = image.naturalWidth;
  canvas.height = image.naturalHeight;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return "";
  context.drawImage(image, 0, 0);
  const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
  const xStep = 4;
  const yStep = 8;
  const columns: { x: number; ratio: number }[] = [];
  const colors = new Map<string, { count: number; r: number; g: number; b: number }>();

  for (let x = 0; x < canvas.width; x += xStep) {
    let filled = 0;
    let samples = 0;
    for (let y = 0; y < canvas.height; y += yStep) {
      const index = (y * canvas.width + x) * 4;
      const r = pixels[index];
      const g = pixels[index + 1];
      const b = pixels[index + 2];
      if (r < 242 || g < 242 || b < 242) filled += 1;
      samples += 1;
      const max = Math.max(r, g, b);
      const min = Math.min(r, g, b);
      if (max > 80 && max - min > 15 && min < 245) {
        const key = `${r >> 5}-${g >> 5}-${b >> 5}`;
        const color = colors.get(key) ?? { count: 0, r: 0, g: 0, b: 0 };
        color.count += 1;
        color.r += r;
        color.g += g;
        color.b += b;
        colors.set(key, color);
      }
    }
    columns.push({ x, ratio: samples ? filled / samples : 0 });
  }

  const dominant = [...colors.values()].sort((a, b) => b.count - a.count)[0];
  const toHex = (value: number) => Math.round(value).toString(16).padStart(2, "0");
  const colorHint = dominant
    ? `#${toHex(dominant.r / dominant.count)}${toHex(dominant.g / dominant.count)}${toHex(dominant.b / dominant.count)}`
    : "";

  const runs: { start: number; end: number; width: number; ratio: number }[] = [];
  let start = -1;
  for (let index = 0; index <= columns.length; index += 1) {
    const active = index < columns.length && columns[index].ratio >= 0.72;
    if (active && start < 0) start = index;
    if (!active && start >= 0) {
      const end = index - 1;
      const startX = columns[start].x;
      const endX = columns[end].x + xStep;
      const ratio = columns.slice(start, end + 1).reduce((sum, column) => sum + column.ratio, 0) / (end - start + 1);
      runs.push({ start: startX, end: endX, width: endX - startX, ratio });
      start = -1;
    }
  }
  const band = runs
    .filter((run) => run.width / canvas.width >= 0.08)
    .sort((a, b) => b.width - a.width)[0];
  if (!band) return colorHint ? `参考页主色约 ${colorHint}；严格按图保留区域位置。` : "";
  const center = (band.start + band.end) / 2 / canvas.width;
  const side = center < 0.4 ? "左侧" : center > 0.6 ? "右侧" : "中部";
  const height = band.ratio >= 0.84 ? "近全高" : "大面积";
  return `检测到${side}${height}色块栏，位于页面 ${Math.round(band.start / canvas.width * 100)}%～${Math.round(band.end / canvas.width * 100)}% 宽度范围，栏宽约 ${Math.round(band.width / canvas.width * 100)}%${colorHint ? `，主色约 ${colorHint}` : ""}。该栏必须保持原位置、原宽度和高度，不得改成顶部或底部色块。`;
}

function fileKind(file: File): "docx" | "pdf" | "image" {
  const extension = file.name.split(".").pop()?.toLowerCase();
  if (extension === "docx" || file.type === "application/vnd.openxmlformats-officedocument.wordprocessingml.document") return "docx";
  if (extension === "pdf" || file.type === "application/pdf") return "pdf";
  if (["png", "jpg", "jpeg", "webp"].includes(extension ?? "") || /^image\/(png|jpeg|webp)$/.test(file.type)) return "image";
  throw new Error("格式不支持：请选择 DOCX、PDF、PNG、JPG 或 WebP；旧版 DOC 请先另存为 DOCX");
}

export async function referenceTemplateFromFile(
  id: string,
  file: File,
  onProgress: ProgressCallback = () => undefined
): Promise<ResumeTemplate> {
  if (!file.size) throw new Error("参考文件为空");
  if (file.size > MAX_FILE_BYTES) throw new Error("参考文件超过 20MB，请压缩后再上传");
  const kind = fileKind(file);
  onProgress("正在准备参考模板…");
  const result = kind === "pdf"
    ? await pdfReference(file, onProgress)
    : kind === "docx"
      ? await docxReference(file, onProgress)
      : await imageReference(file);
  if (!result.images.length) throw new Error("没有可分析的参考页面");
  const name = file.name.replace(/\.[^.]+$/, "") || "AI 参考模板";
  const omitted = result.total > MAX_REFERENCE_PAGES ? `，仅分析前 ${MAX_REFERENCE_PAGES} 页` : "";
  const layoutHint = await analyzeReferenceLayout(result.images[0]).catch(() => "");
  return {
    id,
    name,
    description: `AI 参考模板 · ${kind === "docx" ? "Word" : kind === "pdf" ? "PDF" : "图片"} · ${result.total} 页${omitted}；点击“AI 生成简历”复刻`,
    sections: Object.keys(CATEGORY_LABELS) as Category[],
    xml: "",
    builtin: false,
    reference: {
      fileName: file.name,
      mimeType: file.type || "application/octet-stream",
      originalDataUri: await readAsDataUri(file),
      pageImages: result.images,
      text: result.text,
      layoutHint,
      pageCount: result.images.length,
      totalPages: result.total,
      createdAt: Date.now()
    }
  };
}
