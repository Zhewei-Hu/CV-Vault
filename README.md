# 履历保险库 CV Vault

本地优先、云端可同步的大学生履历与成果证据库：集中维护成果和证明材料，用 AI 对话登记，并生成简历、申请书与支撑材料包。

## 当前能力

- **个人档案**：多账号隔离、个人信息、证件照、七类成果、时间线筛选与搜索。
- **AI 登记**：自然语言、PDF/DOCX/TXT/MD、Excel/CSV 和邮件正文入库。
- **简历生成**：XML 模板、经典渲染，以及基于 PDF/DOCX/图片参考模板的视觉 AI 生成；导出 HTML 和 A4 PDF。
- **材料申请**：生成申请书、真实附件 ZIP 和缺少材料清单。
- **备份迁移**：成果、个人信息、证件照和实际附件一起导出与恢复。
- **多端同步**：Windows 桌面、电脑网页、Android/iOS Capacitor App 共用同一套 Vue 和 Rust 领域逻辑。
- **系统管理**：管理员通过服务器配置任命，可查看账号列表、启停账号并吊销会话。

## 仓库结构

```text
CV-Vault/
├─ src/                       # Vue 3 + TypeScript 前端源码
│  └─ README.md               # 实现说明（架构、目录职责、数据流）
├─ src-tauri/                 # Rust + Tauri 桌面端和 axum 服务端
├─ android/                   # Capacitor Android 原生工程
├─ ios/                       # Capacitor iOS 原生工程
├─ product/                   # 产品文档
│  ├─ README.md               # PRD
│  ├─ user-flow.md            # 用户流程图
│  └─ ui/README.md            # UI 与视觉设计说明
├─ docs/                      # 开发、Agent、移动端和部署文档
├─ examples/                  # 虚构演示档案和示例简历
├─ release/                   # Windows 历史交付包
├─ .github/workflows/         # iOS macOS CI / TestFlight 工作流
├─ capacitor.config.ts        # Capacitor 配置
├─ package.json               # 前端与移动端脚本
└─ README.md                  # 项目入口与部署导航（本文件）
```

> 文档结构只用于组织说明，不改变原有源码、构建配置和运行方式。

## 快速开始

### 环境要求

- Node.js LTS；
- Windows 桌面开发需要 Rust MSVC、Visual Studio「使用 C++ 的桌面开发」和 WebView2；
- Android 构建需要 Java 21、Android SDK Platform 35；
- iOS 构建需要 macOS、Xcode、CocoaPods，或使用 GitHub Actions macOS。

### 运行桌面端

```bash
npm ci
npm run dev:desktop
```

### 运行网页 / 手机服务端

```bash
npm run build
npm run dev:server
```

打开 `http://localhost:1421`。开发时也可以运行 `npm run dev` 打开 Vite 页面；未连接 Rust 服务端时，仅为 localStorage 界面预览。

### 构建 Android

```bash
npm ci
npm run cap:sync
cd android
./gradlew assembleDebug
```

Windows 使用 `.\gradlew.bat assembleDebug`。APK 输出：

```text
android/app/build/outputs/apk/debug/app-debug.apk
```

**每次修改后应使用 `npm run cap:sync`，不要在普通 Web 构建后仅执行 `npx cap sync`，以免丢失原生 API Base URL。**

### 构建 iOS

```bash
npm run cap:sync
cd ios/App
pod install
xcodebuild -workspace App.xcworkspace -scheme App -configuration Debug \
  -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```

TestFlight 工作流位于 `.github/workflows/ios-build.yml`，签名 Secrets 配置见 `docs/mobile.md`。

## 云端部署

生产环境使用：

```text
浏览器 / Capacitor App
→ Nginx（80/443）
→ cv-vault-server（127.0.0.1:1421）
→ SQLite + attachments + 各账号 AI 配置
```

主要路径：

```text
程序：/opt/cv-vault/cv-vault-server
前端：/opt/cv-vault/dist
数据：/var/lib/cv-vault
备份：/var/backups/cv-vault
Nginx：/etc/nginx/sites-available/cv-vault
```

当前短期试用入口：

- Web：`http://47.114.43.238`
- Android APK：`http://47.114.43.238/cv-vault-debug.apk`
- Tailscale 私有备用：`https://cv-vault-prod.tailb667e9.ts.net`

**HTTP 仅用于短期试用；正式部署必须切换域名 + HTTPS，并移除 Android/iOS 的 HTTP 例外配置。**完整构建、systemd、备份、管理员任命和更新步骤见 [`docs/deployment.md`](docs/deployment.md)。

## 文档导航

| 文档 | 内容 |
| --- | --- |
| [`src/README.md`](src/README.md) | 实现说明、前端/后端目录职责、数据模型与请求流程 |
| [`product/README.md`](product/README.md) | 产品需求文档（PRD） |
| [`product/user-flow.md`](product/user-flow.md) | 用户与管理员流程图 |
| [`product/ui/README.md`](product/ui/README.md) | 吉卜力视觉规范和响应式布局 |
| [`docs/deployment.md`](docs/deployment.md) | 云端构建、部署、运维与备份 |
| [`docs/mobile.md`](docs/mobile.md) | Capacitor、Android、iOS 和 TestFlight |
| [`docs/agent.md`](docs/agent.md) | Agent 回路、提示词、RAG、视觉模型与材料校验 |
| [`docs/developer.md`](docs/developer.md) | 详细开发架构 |
| [`docs/usage.md`](docs/usage.md) | 使用与部署指南 |
| [`docs/product.md`](docs/product.md) | 原始产品设计说明 |

## 验证

```bash
npm run build
npm run build:capacitor
cargo test --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml
```

测试和开发请使用独立 `CVVAULT_DATA_DIR`，避免接触真实个人档案。发布前还应验证账号隔离、PDF.js Worker MIME、文档解析、附件迁移、AI 视觉模型、PDF 下载和手机系统分享。
