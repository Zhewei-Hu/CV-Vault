import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig(async () => ({
  plugins: [vue()],
  clearScreen: false,
  server: {
    // Tauri 桌面开发约定使用 1420 端口；Kimi 预览启动时可通过 CLI 参数覆盖
    port: 1420,
    strictPort: true,
    host: "localhost",
    // 网页 / 手机端：/api 代理到 Rust 服务端（cv-vault-server，1421）
    proxy: {
      "/api": "http://localhost:1421"
    },
    // Rust 编译产物在 src-tauri/target 下不断变化且文件被占用，必须排除监听
    watch: {
      ignored: ["**/src-tauri/target/**", "**/dist/**"]
    }
  },
  build: {
    target: ["es2021", "chrome100", "safari13"],
    minify: "esbuild",
    sourcemap: false
  }
}));
