# Agent 设计

## 1. 模块边界

Agent 只在 `src-tauri/src/agent/`。前端 `src/services/ai/` 仅负责配置合并、消息持久化和调用适配。

```text
src-tauri/src/agent/
├── mod.rs                 # AIConfig、消息、工具调用与结果契约
├── client.rs              # OpenAI 兼容 HTTP 客户端
├── conversation.rs        # 登记 Agent Loop
├── tools.rs               # register / update / delete 工具
├── runtime.rs             # 回路上限与可观察事件
├── materials.rs           # 真实材料状态、缺项与 ZIP
├── resume.rs              # AI 简历 HTML
├── polish.rs              # 描述润色
└── prompts/
    ├── register.rs        # 分类、日期、校验、少样本、上下文
    ├── materials.rs       # 材料匹配与申请书 JSON 契约
    ├── resume.rs          # 模板学习与 HTML 输出契约
    └── polish.rs          # 简历语言润色契约
```

## 2. 登记回路

```text
用户文字 / 文件提取文本 / 邮件
→ RAG 检索最近用户消息（最多 5 条）
→ 当前日期 + 个人信息 + 真实档案 + 启用 Skill
→ function calling
→ Rust 参数校验与 SQLite 写入
→ 工具结果回传模型
→ 简短回复 + 真实条目锚点
→ 可编辑资料卡
```

没有草稿确认层。`register_entry` 直接入库；`update_entry` 先读后合并；`delete_entry` 按真实 id 删除。资料卡编辑与 AI 工具走同一个数据层。

规则重点：

- 当前日期和星期由 `timeutil.rs` 计算，不使用模型记忆；
- CET、NCRE 等标准化考试归 `certificate`，校内成绩归 `course`；
- 成绩表与成绩邮件只形成一条学业汇总，优势科目放 `extras.strengths`；
- 明显异常分数和日期先澄清，格式错误由工具再次拦截；
- 回复简短，字段由资料卡展示，不输出 JSON 让用户复制。

`LoopPolicy.max_iterations` 默认 5。`AgentEvent` 记录 model / tool / completed / iteration_limit 等阶段，为规划、重试和反思扩展保留出口，但不保存私有思维链。

## 3. 材料通道

```text
通知 / 需求
→ AI 返回申请书与 entryId 对应关系
→ Rust 查询真实条目与附件
→ 读取成功才标记 ready，否则 missing
→ 支撑材料/* + 申请书.md + 缺少材料清单.md
```

模型只返回：

```json
{
  "application": "申请书 Markdown",
  "materials": [{"name": "本科成绩单", "entryId": "真实 id", "note": "说明"}]
}
```

模型不能声明附件已存在，也不能直接提供文件。空文件可以打包；学业材料只列一条汇总。

## 4. 简历与润色

- 简历：XML 是设计范例，模型结合选中成果、个人信息和用户意见直接生成完整 HTML；照片使用 `__PHOTO__` 占位。
- 润色：返回 id 与描述映射，不写数据库。
- 经典 XML 渲染器作为无 AI 保底。
- HTML 与 PDF 共用前端导出文档，PDF 生成不属于模型职责。

## 5. RAG、Skill 与个人记忆

- RAG 语料在 SQLite `knowledge`，当前按关键词评分；事实扩充修改 `rag.rs` 或导入带 `knowledge` 的 Skill。
- Skill 按账号保存，`prompt` 只注入该账号的登记提示词，`enabled` 控制启停；附带的 RAG 知识仍是实例公共语料。
- 档案摘要包含真实 id，供修改和删除定位。
- 个人侧写只归纳类别结构、最近动态、意向、缺口和优势科目，不虚构能力。
- 前端按账号命名空间保存最近 100 条会话，包含工具消息和资料卡恢复信息，退出再登录其他账号不会看到原会话。

## 6. 配置与安全

`AIConfig = baseUrl + apiKey + model + temperature? + enableWebSearch`。设置页保存到当前账号的 `users/<user_id>/ai.config.json`，每次请求统一合并后端配置；`CVVAULT_AI_CONFIG` 仅作为部署级公共兜底。`temperature` 留空时不进入模型请求，由服务商使用默认值；只有模型明确要求固定温度时才填写。

`web_search` 仅用于智谱接口；PPIO 等兼容服务必须关闭。上传文档只作为模型输入，不被自动视为已保存证明。

## 7. 视觉参考模板

DOCX、PDF、PNG、JPG、WebP 上传后作为 AI 参考模板：前端将文件转换为最多 3 张页面图、可选文字和版式说明，后端按 OpenAI 兼容视觉消息发送给模型。

因此：

- 当前模型必须支持图片理解（vision / multimodal）；
- `vision not support` 表示配置的是纯文本模型，不是 PDF 损坏或网络问题；
- 解决方法是在设置中换成服务商支持的视觉模型，或改用 XML/经典渲染；
- 参考文件中的人物和经历不能作为当前简历的数据来源；
- 参考文件最多 20MB，PDF 最多分析前 3 页；
- 服务端必须把 `.mjs` 返回为 `text/javascript`，否则 PDF.js Worker 无法加载。

## 8. 云端与原生 App

Web 和 App 都调用同一个 Rust Agent。Capacitor 通过 `VITE_API_BASE_URL` 连接服务端，桌面通过 Tauri `invoke`，网页通过同源 `/api`。登录 token 决定账号上下文，Agent 不接收前端直接指定的账号 ID。

原生构建必须使用 `npm run build:capacitor` 或 `npm run cap:sync`，避免普通 Web 构建覆盖原生 API 配置。CORS 默认允许常见 Capacitor 来源，额外域名通过 `CVVAULT_CORS_ORIGINS` 注入。

## 9. 修改检查清单

1. 先明确属于提示词、工具、数据模型、文件解析还是 UI，不跨层堆逻辑。
2. 新工具同时更新 Schema、执行器、类型与测试。
3. 新字段检查 `types.ts`、`db.rs`、备份、资料卡和简历。
4. 新输入格式只扩展 `importer.rs`，语义仍交给登记回路。
5. 桌面与网页必须复用同一 Rust 实现。
6. 用虚构、隔离数据测试，不调用真实个人档案。
