# CV Vault 实现说明

前端使用 Vue 3 + TypeScript + Vite，后端使用 Rust：桌面端通过 Tauri 2 运行，网页与手机端通过 axum 服务端运行，Capacitor 负责把同一套前端包装成 Android/iOS App。数据统一保存在 SQLite 和附件目录中。

## 一、Tauri 与运行形态

**Tauri 是用 Web 技术开发桌面应用的框架。**它使用操作系统自带 WebView 显示 Vue 页面，用 Rust 提供本地能力，安装时不需要用户单独安装 Node.js。

在本项目中，Tauri 负责：

1. 按 `src-tauri/tauri.conf.json` 加载前端页面；
2. 通过 `invoke("命令名", 参数)` 暴露登录、数据库、附件、文件解析和 AI 命令；
3. 在系统应用数据目录创建 SQLite、附件和各账号配置。

同一份 Rust 代码还编译出 `cv-vault-server`，通过 axum 提供 `/api` 和静态网页。`src/services/data.ts` 根据环境选择通道：

| 形态 | 调用方式 | 数据位置 |
| --- | --- | --- |
| Tauri 桌面 | Rust `invoke` | 本机应用数据目录 |
| 网页 / 手机浏览器 | 同源 HTTP `/api` | 服务端 SQLite 与附件目录 |
| Capacitor App | `VITE_API_BASE_URL + /api` | 云服务器 |
| 纯浏览器预览 | localStorage | 当前浏览器，不含真实 AI 和附件 |

## 二、请求与同步流程

```text
Vue 页面
→ services/data.ts / services/ai/turn.ts
→ 桌面 invoke 或网页 /api
→ src-tauri 领域层（auth / db / importer / agent / backup）
→ SQLite + attachments + users/<账号ID>/ai.config.json
```

### Web 与 App 云端同步

1. 登录后服务器返回 `user.id + token`；
2. 前端通过 `Authorization: Bearer <token>` 调用同一批接口；
3. `services/api.ts` 将网页同源路径与原生 API Base URL 统一处理；
4. 设置页显示账号 ID、服务器地址和最近同步时间；
5. “立即同步”重新拉取成果与个人信息，App 不维护另一套离线数据库。

## 三、源码目录职责

```text
src/
├─ main.ts                         # 应用入口
├─ style.css                       # 全局吉卜力主题、布局和原生安全区域
├─ types.ts                        # Entry、Profile、AuthUser、ManagedUser 等类型
├─ App.vue                         # 登录门禁、工作区导航、管理员入口和同步
├─ components/
│  ├─ AuthPage.vue                 # 注册登录
│  ├─ ProfileForm.vue              # 个人信息和证件照
│  ├─ Dashboard.vue                # 首页统计与个人侧写
│  ├─ Timeline.vue                 # 时间线筛选、搜索与编辑
│  ├─ AIChat.vue                   # AI 对话、文件/邮件、Skill
│  ├─ ResumeGenerator.vue          # XML/参考模板、AI/经典生成、导出
│  ├─ MaterialsPage.vue            # 申请书、材料状态、ZIP
│  ├─ SettingsPage.vue             # AI 配置和云端同步
│  ├─ AdminUsersPage.vue           # 管理员账号列表与启停
│  ├─ entry/                       # 手动表单和 AI 可编辑资料卡
│  └─ ui/                          # 日历、附件选择器、线性图标
├─ services/
│  ├─ data.ts                      # 数据通道、鉴权、附件、文件解析、管理员接口
│  ├─ api.ts                       # API Base URL、Capacitor 识别与兼容超时
│  ├─ accountScope.ts              # 浏览器缓存按账号隔离
│  ├─ mockAuth.ts                  # 纯浏览器预览账号
│  └─ ai/                          # AI 调用、配置合并与最近 100 条会话
├─ resume/
│  ├─ templates.ts                 # 内置与自定义 XML 模板
│  ├─ renderer.ts                  # 经典确定性 HTML 渲染
│  ├─ reference.ts                 # PDF/DOCX/图片 → AI 参考页面图和固定版式缓存
│  └─ pdf.ts                       # html2canvas + jsPDF 导出 A4 PDF
└─ utils/
   ├─ download.ts                  # 浏览器下载与原生系统分享
   ├─ portraitPhoto.ts             # 证件照规范化（295 × 413）
   └─ portrait.ts                  # 首页个人侧写

src-tauri/
├─ tauri.conf.json                 # 桌面窗口与打包配置
└─ src/
   ├─ main.rs                      # 桌面入口
   ├─ lib.rs                       # Tauri 命令装配
   ├─ bin/server.rs                # axum REST、静态托管、CORS、MIME
   ├─ auth.rs                      # 登录会话、管理员邮箱、账号启停
   ├─ db.rs                        # SQLite、成果、附件、Skill、多账号隔离
   ├─ config.rs                    # 各账号独立 AI 配置
   ├─ importer.rs                  # Excel/CSV/PDF/DOCX/TXT/MD 解析
   ├─ backup.rs                    # 含附件备份与按账号覆盖恢复
   ├─ rag.rs                       # 公共知识检索
   ├─ timeutil.rs                  # 日期与 ISO 时间
   └─ agent/                       # 唯一 Agent 实现，详见 docs/agent.md

android/                            # Capacitor Android 工程
ios/                                # Capacitor iOS 工程
capacitor.config.ts                 # App ID、Web 目录和原生兼容配置
.github/workflows/ios-build.yml     # iOS CI 与 TestFlight 上传
```

## 四、数据库结构

实际数据库文件为数据目录下的 `cvvault.db`。个人相关表都带 `user_id`，账号之间互相隔离。

### `users`

| 字段 | 说明 |
| --- | --- |
| `id` | 随机账号 ID |
| `name` | 姓名 |
| `email` | 唯一登录邮箱 |
| `password_salt` | 密码盐 |
| `password_hash` | 加盐 SHA-256 哈希 |
| `created_at` | 注册时间 |
| `disabled_at` | 禁用时间，空表示正常 |

管理员身份不存为前端可修改的布尔字段，而是由后端根据 `CVVAULT_ADMIN_EMAILS` 实时计算。

### `sessions`

保存随机登录令牌、所属账号和创建时间。禁用账号时后端删除该账号全部会话。

### `entries`

联合主键为 `user_id + id`，主要字段：

- `category / title / start_date / end_date / level / description`；
- `tags_json`：标签数组；
- `attachment_path`：附件路径；
- `created_at`：创建时间；
- `extras_json`：GPA、排名、优势科目等扩展字段。

### `profile`

联合主键为 `user_id + key`，保存姓名、学校、专业、照片等键值信息。

### `attachments`

记录附件路径、账号归属和上传时间。读取附件时必须通过当前账号鉴权，不能凭其他账号路径读取。

### `skills`

联合主键为 `user_id + name`，保存技能描述、提示词和启停状态。

### `knowledge`

公共 RAG 语料，包含标题、正文和检索关键词，不属于某个账号的个人档案。

> 各账号的 API Key 不保存在这些业务表中，而是保存在数据目录的 `users/<账号ID>/ai.config.json`。

## 五、AI 与视觉模板

- 普通 XML 简历生成主要使用文本；
- PDF、DOCX、PNG、JPG、WebP 参考模板会转换为最多 3 张页面图，要求当前模型支持视觉输入；
- 如果模型返回 `vision not support`，需要在设置中换成服务商提供的多模态模型，或改用 XML/经典渲染；
- 服务端必须将 `.mjs` 返回为 `text/javascript`，否则 PDF.js Worker 会被浏览器拒绝加载。

## 六、常用命令

```bash
npm run dev:desktop   # 桌面开发
npm run dev:server    # 网页 / 手机服务端（1421）
npm run build         # Web 前端构建
npm run build:capacitor  # 原生 App 前端构建
npm run cap:sync      # 原生构建并同步 Android/iOS
cargo test --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml
```
