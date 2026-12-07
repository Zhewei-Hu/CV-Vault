// 本地 PDF 导出：在隐藏 iframe 中渲染与 HTML 导出相同的文档，
// 再按 A4 页面切分栅格图像。依赖随应用打包，不调用外部服务。
import html2canvas from "html2canvas";
import { jsPDF } from "jspdf";
import { downloadBlob } from "../utils/download";

const A4_WIDTH_MM = 210;
const A4_HEIGHT_MM = 297;
const A4_WIDTH_PX = 794;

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

/** 将完整简历 HTML 导出为 A4 PDF；与 HTML 下载共用同一份文档内容。 */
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
    await waitForAssets(iframeDocument);

    const body = iframeDocument.body;
    const canvas = await html2canvas(body, {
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

    const pdf = new jsPDF({ orientation: "portrait", unit: "mm", format: "a4" });
    const pageHeightPx = Math.floor(canvas.width * (A4_HEIGHT_MM / A4_WIDTH_MM));
    let renderedHeight = 0;
    let page = 0;
    while (renderedHeight < canvas.height) {
      const sliceHeight = Math.min(pageHeightPx, canvas.height - renderedHeight);
      // 每页单独切图，避免 jsPDF 通过负偏移分页时产生重复边缘。
      const pageCanvas = window.document.createElement("canvas");
      pageCanvas.width = canvas.width;
      pageCanvas.height = sliceHeight;
      const context = pageCanvas.getContext("2d");
      if (!context) throw new Error("无法生成 PDF 页面");
      context.fillStyle = "#ffffff";
      context.fillRect(0, 0, pageCanvas.width, pageCanvas.height);
      context.drawImage(
        canvas,
        0,
        renderedHeight,
        canvas.width,
        sliceHeight,
        0,
        0,
        canvas.width,
        sliceHeight
      );
      // 文档高度可能因 iframe 视口多出一两个物理像素，过滤这种纯白尾页。
      const pixels = context.getImageData(0, 0, pageCanvas.width, sliceHeight).data;
      let hasContent = false;
      for (let index = 0; index < pixels.length; index += 64) {
        if (pixels[index] < 250 || pixels[index + 1] < 250 || pixels[index + 2] < 250) {
          hasContent = true;
          break;
        }
      }
      if (!hasContent) {
        if (page === 0) throw new Error("简历没有可导出的内容");
        break;
      }
      if (page > 0) pdf.addPage();
      pdf.addImage(
        pageCanvas.toDataURL("image/jpeg", 0.95),
        "JPEG",
        0,
        0,
        A4_WIDTH_MM,
        sliceHeight * (A4_WIDTH_MM / canvas.width),
        undefined,
        "FAST"
      );
      renderedHeight += sliceHeight;
      page += 1;
    }
    downloadBlob(filename, pdf.output("blob"));
  } finally {
    iframe.remove();
  }
}
