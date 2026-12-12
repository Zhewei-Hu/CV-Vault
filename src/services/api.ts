import { Capacitor } from "@capacitor/core";

/** 原生 App 的服务器地址由 VITE_API_BASE_URL 注入；网页默认同源。 */
const configured = (import.meta.env.VITE_API_BASE_URL as string | undefined)?.trim() ?? "";

export const API_BASE_URL = configured.replace(/\/+$/, "");
export const isNativeApp = Capacitor.isNativePlatform();

/** 将 /api/... 解析为网页同源地址或原生 App 的绝对 HTTPS/HTTP 地址。 */
export function apiUrl(path: string): string {
  if (/^https?:\/\//i.test(path)) return path;
  const normalized = path.startsWith("/") ? path : `/${path}`;
  return `${API_BASE_URL}${normalized}`;
}

/** 不依赖 AbortSignal.timeout，兼容较旧的 Android System WebView。 */
export async function fetchWithTimeout(
  path: string,
  init: RequestInit = {},
  timeoutMs = 6000
): Promise<Response> {
  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetch(apiUrl(path), { ...init, signal: controller.signal });
  } finally {
    window.clearTimeout(timer);
  }
}
