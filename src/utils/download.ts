/** 浏览器与 Tauri Webview 共用的文件下载工具。 */

/** 保存任意二进制内容，并在下一事件循环释放临时对象 URL。 */
export function downloadBlob(filename: string, blob: Blob): void {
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
export function downloadText(filename: string, text: string, mime: string): void {
  downloadBlob(filename, new Blob([text], { type: mime }));
}

/** 保存后端以 number[] 返回的文件内容。 */
export function downloadBytes(filename: string, bytes: number[], mime: string): void {
  downloadBlob(filename, new Blob([new Uint8Array(bytes)], { type: mime }));
}
