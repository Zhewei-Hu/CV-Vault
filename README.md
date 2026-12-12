# 履历保险库 CV Vault

本地优先的大学生履历与成果管理系统：集中维护成果和证明，用 AI 对话登记，并生成简历、申请书与支撑材料包。

## 功能一览

- **多账号档案**：注册登录后，各账号的个人信息、成果、附件、AI 配置与会话数据独立保存；支持按部署环境指定管理员并管理账号启停。
- **AI 登记**：自然语言直接入库；资料卡可编辑、删除和补传证明；对话跨页面保留。
- **文件输入**：PDF、DOCX、TXT、MD、Excel、CSV，以及粘贴邮件正文。
- **简历**：内置 XML 支持经典渲染与 AI 生成；AI 可选择中文或英文版；DOCX、PDF、图片可作为参考模板复刻；下载 HTML 或 A4 PDF。
- **材料申请**：根据通知生成申请书、真实附件 ZIP 和缺少材料清单。
- **完整备份**：成果、个人信息和实际附件一起迁移；导入为完整覆盖。
- **三端共用**：Windows 桌面、电脑网页、局域网手机浏览器。

首次启动的真实 SQLite 档案为空，新注册账号也从空档案开始。演示数据不会自动写入，需要时可导入 `examples/完整档案-含证明材料.json`。旧版共享档案会自动保留并归属最早注册的账号；若旧库尚无账号，则由首个注册账号认领。

## 快速开始

环境：Node.js LTS、Rust（MSVC）、Visual Studio「使用 C++ 的桌面开发」、Windows WebView2。

```bash
npm install
npm run dev:desktop
```

网页 / 手机服务端：

```bash
npm run build
npm run dev:server
```

打开 `http://localhost:1421`。手机与电脑连接同一局域网后访问 `http://电脑IP:1421`。

只运行 `npm run dev` 会打开 Vite 页面；未连接 Rust 服务端时仅为 localStorage 界面预览，不含真实 AI 和附件功能。

## AI 设置

进入应用的「设置」，填写 OpenAI 兼容接口地址、模型 ID 和 API Key。无需手写 JSON。

PPIO 接口地址：`https://api.ppio.com/openai/v1`。PPIO 不启用 `web_search`；联网开关仅用于支持该能力的智谱接口。

密钥保存在后端数据目录的 `users/<账号ID>/ai.config.json`，不会进入安装包、前端构建产物或个人档案备份。`CVVAULT_AI_CONFIG` 可作为部署级公共兜底配置。

## 文档导航

| 文档 | 适合读者 | 内容 |
| --- | --- | --- |
| [使用与部署](docs/usage.md) | 使用者、部署者 | 安装、三端启动、AI 设置、导入导出、故障排查 |
| [开发架构](docs/developer.md) | 开发者 | 目录职责、数据流、接口、扩展点、测试构建 |
| [Agent 设计](docs/agent.md) | Agent 开发者 | 登记回路、提示词、工具、RAG、材料与简历通道 |
| [产品与设计](docs/product.md) | 产品、设计、运营 | 产品定位、用户闭环、页面与设计原则 |

## 工程结构

```text
src/
├── components/           # Vue 页面与交互组件
│   ├── entry/            # 成果表单、可编辑 AI 资料卡
│   └── ui/               # 日历、附件选择器
├── services/
│   ├── data.ts           # 带账号鉴权的数据与文件解析统一通道
│   ├── accountScope.ts   # 浏览器本地缓存的账号命名空间
│   ├── ai/               # AI 配置、会话、调用适配与共享类型
│   └── mockAuth.ts       # 纯浏览器预览账号
├── resume/               # XML 模板、AI 参考文件转换、经典渲染与 PDF 导出
└── utils/                # 下载、个人侧写等通用工具
src-tauri/src/
├── agent/                # 唯一的 Agent 实现：回路、工具、提示词
├── bin/server.rs         # axum REST 与静态页面服务
├── db.rs                 # SQLite、附件、账号与 Skill 持久化
├── importer.rs           # 表格与文档文本提取
├── backup.rs             # 完整备份与覆盖恢复
├── config.rs             # AI 配置校验与保存
├── auth.rs               # 本地账号与会话
├── rag.rs                # 本地知识检索
└── lib.rs                # Tauri 命令装配
examples/                  # 虚构测试档案与示例
release/                   # Windows 交付包
```

**为什么只有后端保留 `agent` 目录？** 提示词、工具调用、数据库写入、RAG 和材料校验都属于智能体本身，集中在 Rust 后端。`src/services/ai` 只负责把界面请求送到后端，不实现第二套 Agent。

## 验证

```bash
npm run build
cd src-tauri
cargo fmt
cargo test
cargo check
```

测试和开发请使用独立 `CVVAULT_DATA_DIR`，避免接触真实档案。发布前还应隔离验证文档解析、覆盖导入、PDF 下载和首次空数据库。
