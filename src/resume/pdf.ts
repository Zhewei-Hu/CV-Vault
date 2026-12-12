// 本地 PDF 导出：在隐藏 iframe 中渲染与 HTML 导出相同的文档，
// 使用固定 A4 纸张，并按有效内容均衡分页，避免切断文字或产生过空尾页。
import html2canvas from "html2canvas";
import { jsPDF } from "jspdf";
import { downloadBlob } from "../utils/download";

const A4_WIDTH_MM = 210;
const A4_HEIGHT_MM = 297;
const A4_WIDTH_PX = 794;
const SINGLE_PAGE_FIT_LIMIT = 1.15;
const MIN_PAGE_CONTENT_RATIO = 0.32;

/** 等待 iframe 内的照片和字体就绪，避免导出空白图片或字体跳变。 */
async function waitForAssets(document: Document): Promise<void> {
  await Promise.all(
    Array.from(document.images).map(async (image) => {
      if (image.complete) return;
      await new Promise<void>((resolve) => {
        image.addEventListener("load", () => resolve(), { once: true });
        image.addEventListener("error", () => resolve(), { once: true });
      });
    })
  );
  await document.fonts?.ready;
}

/** PDF 使用纯白纸张：去除 AI 模板常见的浅灰 body 底色和外层卡片阴影。 */
function preparePdfPaper(document: Document): void {
  const style = document.createElement("style");
  style.setAttribute("data-pdf-paper", "");
  style.textContent = `
    @page { size: A4; margin: 0; }
    html, body { background: #ffffff !important; }
    html:not([data-reference-resume]) body > div,
    html:not([data-reference-resume]) body > main,
    html:not([data-reference-resume]) body > article,
    html:not([data-reference-resume]) body > section {
      background-color: #ffffff !important;
      background-image: none !important;
      box-shadow: none !important;
    }
    html[data-reference-resume] body > * {
      box-shadow: none !important;
    }
  `;
  (document.head ?? document.documentElement).appendChild(style);
}

function sliceCanvas(source: HTMLCanvasElement, start: number, height: number): HTMLCanvasElement {
  const pageCanvas = window.document.createElement("canvas");
  pageCanvas.width = source.width;
  pageCanvas.height = height;
  const context = pageCanvas.getContext("2d");
  if (!context) throw new Error("无法生成 PDF 页面");
  context.fillStyle = "#ffffff";
  context.fillRect(0, 0, pageCanvas.width, pageCanvas.height);
  context.drawImage(
    source,
    0,
    start,
    source.width,
    height,
    0,
    0,
    source.width,
    height
  );
  return pageCanvas;
}

/**
 * 统计每一行的深色像素，用于寻找文字之间的空白分页位置。
 * 同时裁掉 html2canvas 可能附带的纯空白底部，避免产生空白尾页。
 */
function analyzeContentRows(canvas: HTMLCanvasElement): {
  rows: Uint32Array;
  contentBottom: number;
} {
  const context = canvas.getContext("2d");
  if (!context) throw new Error("无法读取简历渲染结果");
  const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
  const rows = new Uint32Array(canvas.height);
  let lastContentRow = -1;

  for (let y = 0; y < canvas.height; y += 1) {
    let activity = 0;
    // 横向抽样足够识别文字和边框，同时避免逐像素扫描造成导出卡顿。
    for (let x = 0; x < canvas.width; x += 4) {
      const index = (y * canvas.width + x) * 4;
      if (pixels[index] < 232 || pixels[index + 1] < 232 || pixels[index + 2] < 232) {
        activity += 1;
      }
    }
    rows[y] = activity;
    if (activity > 0) lastContentRow = y;
  }

  if (lastContentRow < 0) return { rows, contentBottom: 0 };
  // 保留约 24 CSS px 的底部留白（画布 scale = 2）。
  return { rows, contentBottom: Math.min(canvas.height, lastContentRow + 48) };
}

/** 在目标位置附近寻找最适合分页的空白行，优先避免切到文字或边框。 */
function findPageBreak(
  rows: Uint32Array,
  target: number,
  minimum: number,
  maximum: number
): number {
  const min = Math.max(1, Math.ceil(minimum));
  const max = Math.min(rows.length - 1, Math.floor(maximum));
  if (min >= max) return Math.max(min, Math.min(max, Math.round(target)));

  let best = Math.round(target);
  let bestScore = Number.POSITIVE_INFINITY;
  for (let y = min; y <= max; y += 2) {
    let bandActivity = 0;
    // 分页线前后都检查，确保切在真正的行间隙而非单像素空白。
    for (let offset = -4; offset <= 4; offset += 1) {
      const row = Math.max(0, Math.min(rows.length - 1, y + offset));
      bandActivity += rows[row];
    }
    const distance = Math.abs(y - target) / Math.max(1, max - min);
    const score = bandActivity * 20 + distance;
    if (score < bestScore) {
      bestScore = score;
      best = y;
    }
  }
  return best;
}

function addCanvasPage(
  pdf: jsPDF,
  source: HTMLCanvasElement,
  start: number,
  height: number,
  pageIndex: number,
  fitSinglePage = false
): void {
  const pageCanvas = sliceCanvas(source, start, height);
  let width = A4_WIDTH_MM;
  let heightMm = height * (A4_WIDTH_MM / source.width);
  let x = 0;

  // 仅轻微超出一页时等比缩小，优先避免只有一两条内容的第二张页面。
  if (fitSinglePage && heightMm > A4_HEIGHT_MM) {
    const shrink = A4_HEIGHT_MM / heightMm;
    width *= shrink;
    heightMm = A4_HEIGHT_MM;
    x = (A4_WIDTH_MM - width) / 2;
  }

  if (pageIndex > 0) pdf.addPage("a4", "portrait");
  pdf.addImage(
    pageCanvas.toDataURL("image/jpeg", 0.95),
    "JPEG",
    x,
    0,
    width,
    heightMm,
    undefined,
    "FAST"
  );
}

/** 将完整简历 HTML 导出为固定 A4 PDF；与 HTML 下载共用同一份文档内容。 */
export async function exportResumePdf(filename: string, html: string): Promise<void> {
  const iframe = window.document.createElement("iframe");
  iframe.setAttribute("aria-hidden", "true");
  iframe.style.cssText =
    "position:fixed;left:-10000px;top:0;width:794px;height:1123px;border:0;visibility:hidden;";
  window.document.body.appendChild(iframe);
  try {
    const iframeDocument = iframe.contentDocument;
    if (!iframeDocument) throw new Error("无法建立简历渲染环境");
    iframeDocument.open();
    iframeDocument.write(html);
    iframeDocument.close();
    preparePdfPaper(iframeDocument);
    await waitForAssets(iframeDocument);

    const canvas = await html2canvas(iframeDocument.body, {
      backgroundColor: "#ffffff",
      scale: 2,
      useCORS: true,
      logging: false,
      width: A4_WIDTH_PX,
      windowWidth: A4_WIDTH_PX,
      scrollX: 0,
      scrollY: 0
    });
    if (canvas.width === 0 || canvas.height === 0) throw new Error("简历渲染结果为空");

    const { rows, contentBottom } = analyzeContentRows(canvas);
    if (contentBottom === 0) throw new Error("简历没有可导出的内容");

    const pdf = new jsPDF({ orientation: "portrait", unit: "mm", format: "a4" });
    const pageHeightPx = Math.floor(canvas.width * (A4_HEIGHT_MM / A4_WIDTH_MM));

    if (contentBottom <= pageHeightPx) {
      addCanvasPage(pdf, canvas, 0, contentBottom, 0);
    } else if (contentBottom <= pageHeightPx * SINGLE_PAGE_FIT_LIMIT) {
      addCanvasPage(pdf, canvas, 0, contentBottom, 0, true);
    } else {
      const pageCount = Math.ceil(contentBottom / pageHeightPx);
      const minPageHeight = Math.floor(pageHeightPx * MIN_PAGE_CONTENT_RATIO);
      let start = 0;

      for (let pageIndex = 0; pageIndex < pageCount; pageIndex += 1) {
        const remainingPages = pageCount - pageIndex;
        let end = contentBottom;
        if (remainingPages > 1) {
          const pagesAfter = remainingPages - 1;
          // 每页都保留合理内容量，防止最后一页只有孤立的一小段。
          const minimum = Math.max(
            start + minPageHeight,
            contentBottom - pagesAfter * pageHeightPx
          );
          const maximum = Math.min(
            start + pageHeightPx,
            contentBottom - pagesAfter * minPageHeight
          );
          const target = start + Math.round((contentBottom - start) / remainingPages);
          const searchRadius = Math.floor(pageHeightPx * 0.12);
          end = findPageBreak(
            rows,
            target,
            Math.max(minimum, target - searchRadius),
            Math.min(maximum, target + searchRadius)
          );
        }

        const sliceHeight = end - start;
        if (sliceHeight <= 0 || sliceHeight > pageHeightPx) {
          throw new Error("简历分页失败，请调整内容后重试");
        }
        addCanvasPage(pdf, canvas, start, sliceHeight, pageIndex);
        start = end;
      }
    }

    await downloadBlob(filename, pdf.output("blob"));
  } finally {
    iframe.remove();
  }
}
