# 开发架构

## 1. 技术栈与运行方式

- Vue 3 + TypeScript + Vite：三端共用界面。
- Rust + Tauri 2：Windows 桌面命令与本地数据。
- Rust + axum：网页 / 手机 REST 与静态页面服务。
- SQLite + 附件目录：结构化档案和真实文件。
- OpenAI 兼容接口：登记、材料、简历、润色。
- pdf-extract + quick-xml + calamine：后端文件文本提取。
- html2canvas + jsPDF：随应用打包的本地 PDF 导出。

```text
桌面 Vue ─ invoke ───────────────┐
网页 Vue ─ /api（开发时 Vite 代理）├─ Rust 领域层 ─ SQLite / attachments
手机 Vue ─ /api（axum :1421）────┘              └─ Agent / RAG / backup
```

纯浏览器 mock 仅用于界面预览，不模拟 AI、真实附件和服务端数据库。

## 2. 目录职责

```text
src/
├── components/           # 页面、资料卡、日历、附件交互
├── services/
│   ├── data.ts           # 数据、配置、附件、文件解析统一通道与 token 注入
│   ├── accountScope.ts   # localStorage / IndexedDB 的账号命名空间
│   ├── ai/
│   │   ├── turn.ts       # 各 AI 通道调用与后端配置合并
│   │   ├── config.ts     # 界面配置与非敏感缓存
│   │   ├── memory.ts     # 最近 100 条会话持久化
│   │   ├── types.ts      # 前后端 AI 消息与工具类型
│   │   └── index.ts      # AI 服务公开出口
│   └── mockAuth.ts       # 浏览器预览账号
├── resume/
│   ├── templates.ts      # 内置 / 自定义 XML 模板
│   ├── reference.ts      # DOCX / PDF / 图片 → AI 参考页面图与 IndexedDB
│   ├── renderer.ts       # 经典确定性 HTML 渲染
│   └── pdf.ts            # 同一 HTML 文档 → A4 PDF
└── utils/download.ts     # Blob / 文本 / 字节统一下载
src-tauri/src/
├── lib.rs                # Tauri State 与 Commands 装配
├── bin/server.rs         # REST、静态托管、CORS
├── db.rs                 # SQLite 模型、查询、附件、Skill、账号
├── backup.rs             # v2 完整备份、v1 兼容、覆盖导入
├── auth.rs               # 密码哈希与会话 token
├── config.rs             # AI 配置校验与安全保存
├── importer.rs           # Excel / CSV / PDF / DOCX / TXT / MD
├── rag.rs                # 知识种子与关键词检索
├── timeutil.rs           # 当前日期与 ISO 时间
└── agent/                # 唯一的 Agent 实现
```

前端 `services/ai` 不是第二套 Agent。提示词、工具、模型回路和事实校验只在后端 `src-tauri/src/agent` 维护。新能力优先扩展 Rust 领域层，再由 `lib.rs` 和 `server.rs` 做薄适配，避免桌面与网页行为分叉。

## 3. 核心数据模型

```sql
entries(
  user_id TEXT NOT NULL,
  id TEXT NOT NULL,
  category TEXT NOT NULL,
  title TEXT NOT NULL,
  start_date TEXT NOT NULL,
  end_date TEXT,
  level TEXT,
  description TEXT,
  tags_json TEXT NOT NULL DEFAULT '[]',
  attachment_path TEXT,
  created_at TEXT NOT NULL,
  extras_json TEXT NOT NULL DEFAULT '{}',
  PRIMARY KEY (user_id, id)
)
profile(user_id TEXT, key TEXT, value TEXT, PRIMARY KEY (user_id, key))
knowledge(id INTEGER PRIMARY KEY, title TEXT UNIQUE, content TEXT, keywords TEXT)
skills(user_id TEXT, name TEXT, description TEXT, prompt TEXT, enabled INTEGER,
       PRIMARY KEY (user_id, name))
attachments(path TEXT PRIMARY KEY, user_id TEXT, created_at TEXT)
users(id TEXT PRIMARY KEY, name TEXT, email TEXT UNIQUE,
      password_salt TEXT, password_hash TEXT, created_at TEXT, disabled_at TEXT)
sessions(token TEXT PRIMARY KEY, user_id TEXT, created_at TEXT)
```

类别固定为 `course / competition / research / project / volunteer / certificate / internship`。学业只保留一条汇总，`weightedScore / gpa / ranking / strengths` 等不确定字段放 `extras`。

所有个人表查询都必须带 `user_id`，该值只能由后端通过会话 token 解析。复合主键保证不同账号即使从同一备份恢复相同条目 id，也不会互相覆盖。旧版共享数据在启动时迁移：归属最早注册账号；无账号旧库由首个注册账号认领。

管理员由进程环境变量 `CVVAULT_ADMIN_EMAILS` 按邮箱实时计算，不由客户端提交，也不保存默认密码。旧数据库启动时自动补充 `users.disabled_at`。禁用账号时，后端在同一事务中写入状态并删除其全部会话；登录与 token 校验都会拒绝已禁用账号。用户管理只返回账号元数据，不开放跨账号成果、附件、个人信息或 AI 配置读取。

新附件保存在 `attachments/<user_id>/`，`attachments` 表记录路径归属；旧附件路径也会补录归属。桌面和网页都通过鉴权后的附件命令 / 接口读取，不能凭其他账号的路径访问。AI 配置保存于 `users/<user_id>/ai.config.json`。真实成果数据库首次为空，RAG 知识种子不属于个人档案。

## 4. 文件输入数据流

```text
File
→ services/data.ts 读取字节
→ Tauri parse_document / parse_excel 或同名 REST
→ Rust 只提取文本 / 网格
→ AIChat 附加输入说明
→ 后端登记 Agent
→ 工具校验并写 SQLite
→ 可编辑资料卡
```

普通文档限 16 MB、40,000 字符。DOCX 读取 `word/document.xml`；PDF 提取文本层；无文本扫描件明确提示 OCR；TXT / MD 要求 UTF-8。解析不自动创建成果，也不自动保存证明附件。

Excel / CSV 保留二维网格，AI 提炼汇总指标与优势科目。测试位于 `importer.rs`，覆盖 DOCX、TXT、错误格式和 Unicode 安全截断。

## 5. 简历与下载

AI 内置通道：模板 XML + 个人信息 + 选中成果 + 用户意见 → 完整 HTML。AI 参考通道：用户上传文件经 `reference.ts` 转为最多 3 张页面图与可选文字，经 OpenAI 兼容视觉消息生成 HTML，参考文件中的示例数据禁止写入结果。经典通道：程序解析 XML，无 AI 也可输出。两种导出共用 `buildExportDocument()`，照片先转 data URI。

`resume/pdf.ts` 在隐藏 iframe 中等待图片和字体，再用 html2canvas 渲染、jsPDF 按 A4 切页。输出为栅格化 PDF，主要保证视觉一致性，不承诺矢量文本或可编辑排版。

`utils/download.ts` 统一备份、材料 ZIP、HTML 和 PDF 下载，避免组件重复创建 Blob 和链接。

## 6. REST 接口

除健康检查、注册、登录外，REST 请求都需携带 `Authorization: Bearer <token>`；静态页面除外。退出及会话校验仍使用既有 auth 请求体。桌面命令同样接收 token，并在 Rust 侧解析账号。

| 方法与路径 | 用途 |
| --- | --- |
| `GET /api/health` | 后端模式探测 |
| `POST /api/auth/register|login|logout|me` | 本地账号与会话 |
| `GET /api/admin/users` | 管理员查询账号元数据 |
| `PUT /api/admin/users/{id}` | 管理员启用 / 禁用账号 |
| `GET/POST /api/entries` | 查询 / upsert |
| `PUT/DELETE /api/entries/{id}` | 更新 / 删除 |
| `GET/POST /api/backup` | 导出 / 覆盖导入完整备份 |
| `GET/PUT /api/profile` | 读取 / 覆盖个人信息 |
| `POST /api/attachments` | 保存附件 |
| `POST /api/attachments/read` | 读取附件字节 |
| `GET /api/attachments/content?path=...` | 浏览器附件预览 |
| `POST /api/parse_excel` | 解析表格 |
| `POST /api/parse_document` | 提取普通文档文本 |
| `POST /api/ai_turn` | 登记 Agent Loop |
| `POST /api/ai_polish` | 描述润色 |
| `POST /api/ai_resume` | AI 简历 HTML |
| `POST /api/ai_materials` | 申请书、材料状态与 ZIP |
| `GET/POST /api/skills` | 列出 / 导入 Skill |
| `PUT/DELETE /api/skills/{name}` | 启停 / 删除 Skill |
| `GET/PUT /api/ai_config` | 读取 / 保存 AI 配置 |

Tauri 命令与领域操作一一对应。界面保存配置使用 `save_ai_config` / `saveAIConfigFile`，名称不再误导为用户导入 JSON。

## 7. 备份契约

```json
{
  "app": "cv-vault",
  "version": 2,
  "exportedAt": "ISO 时间",
  "entries": [],
  "profile": {"name": "..."},
  "attachments": [
    {"sourcePath": "原关联键", "fileName": "证明.pdf", "dataBase64": "..."}
  ]
}
```

`dataBase64` 空字符串是合法零字节材料，`null` 是待补。导入先校验整个备份，再事务替换**当前账号**的成果与个人信息并只清理该账号附件。其他账号不受影响。v1 备份也按完整覆盖处理，坏备份不能清空现有档案。

## 8. Agent 扩展

专项说明见 [Agent 设计](agent.md)。常用修改点：

- 分类、日期、分数规则：`agent/prompts/register.rs`；
- 新登记工具：`agent/tools.rs`、共享类型、Tauri / REST 调用；
- 材料匹配提示词：`agent/prompts/materials.rs`；
- 文件真实性与 ZIP：`agent/materials.rs`；
- 简历生成：`agent/prompts/resume.rs` 与 `agent/resume.rs`；
- RAG 事实：`rag.rs` 或带 `knowledge` 的 Skill。

不要把 Agent 规则散进 Vue，不保存或展示模型私有思维链。

## 9. 构建与测试

```bash
npm install
npm run build
cd src-tauri
cargo fmt
cargo test
cargo check
cd ..
npm run tauri build -- --bundles msi
cargo build --release --manifest-path src-tauri/Cargo.toml --bin cv-vault-server
```

当前 Rust 18 项单元测试通过，包含双账号成果 / 个人信息 / 附件 / Skill / AI 配置隔离、相同 id 冲突、备份账号边界和旧库迁移。隔离 REST 实测：首次数据库 0 条；TXT / DOCX / PDF 文本正确提取；不支持格式返回 HTTP 400；演示备份恢复 8 条成果与 7 份附件。真实浏览器下载 A4 PDF 成功，经页面渲染检查为 1 页、无空白页和渲染警告。发布验证必须使用独立 `CVVAULT_DATA_DIR`，不得接触真实档案。

## 10. 已知边界

- 已支持私有部署下的多账号数据隔离；密码仍采用 SHA-256 加盐哈希，公网开放前还应升级慢哈希并配置 HTTPS、限流等安全措施。
- RAG 为关键词检索，尚未引入 embedding。
- 手机端为响应式网页，不是原生 App。
- PDF 导入不含 OCR；PDF 导出主要为栅格化页面。
