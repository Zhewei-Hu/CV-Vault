import type { CapacitorConfig } from "@capacitor/cli";

const config: CapacitorConfig = {
  appId: "com.cvvault.app",
  appName: "履历保险库",
  webDir: "dist",
  bundledWebRuntime: false,
  android: {
    // 仅用于当前 HTTP 试用：WebView 从 https://localhost 请求 HTTP API 时需要允许。
    // 切换正式 HTTPS API 后必须改回 false。
    allowMixedContent: true
  },
  ios: {
    contentInset: "always"
  }
};

export default config;
