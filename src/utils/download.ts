import { Directory, Filesystem } from "@capacitor/filesystem";
import { Share } from "@capacitor/share";
import { isNativeApp } from "../services/api";

function safeFileName(filename: string): string {
  const cleaned = filename.replace(/[\\/:*?"<>|]/g, "_").trim();
  return cleaned || `cv-vault-${Date.now()}`;
}

async function blobToBase64(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let binary = "";
  const chunkSize = 8192;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunkSize));
  }
  return btoa(binary);
}

/** 原生 App：写入应用文档目录并调用 Android/iOS 系统分享。 */
async function shareNativeFile(filename: string, blob: Blob): Promise<void> {
  const directory = Directory.Documents;
  const path = `cv-vault/${Date.now()}-${safeFileName(filename)}`;
  const data = await blobToBase64(blob);
  await Filesystem.writeFile({ path, data, directory, recursive: true });
  const { uri } = await Filesystem.getUri({ path, directory });
  await Share.share({
    title: filename,
    text: `CV Vault 文件：${filename}`,
    url: uri,
    dialogTitle: "保存或分享文件"
  });
}

/** 网页继续触发浏览器下载；Capacitor 原生 App 改为系统分享。 */
export async function downloadBlob(filename: string, blob: Blob): Promise<void> {
  if (isNativeApp) {
    await shareNativeFile(filename, blob);
    return;
  }
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 0);
}

/** 保存文本文件，显式声明 UTF-8 以保留中文。 */
export async function downloadText(filename: string, text: string, mime: string): Promise<void> {
  await downloadBlob(filename, new Blob([text], { type: mime }));
}

/** 保存后端以 number[] 返回的文件内容。 */
export async function downloadBytes(filename: string, bytes: number[], mime: string): Promise<void> {
  await downloadBlob(filename, new Blob([new Uint8Array(bytes)], { type: mime }));
}
