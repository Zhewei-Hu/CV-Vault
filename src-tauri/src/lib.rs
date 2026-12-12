//! Tauri 装配层：注册数据层为全局状态，并把数据库操作暴露为前端可调用的 Commands。
//!
//! 前端通过 `invoke("list_entries")` 等方式调用本层；
//! 所有数据留在用户本机的 SQLite 文件中（本地优先）。
//! 模块对 `cv-vault-server` 二进制（网页 / 手机端 HTTP 服务）公开复用。

use tauri::Manager;

pub mod agent;
pub mod auth;
pub mod backup;
pub mod config;
pub mod db;
pub mod importer;
pub mod rag;
pub mod timeutil;
use agent::{AIConfig, AgentTurnResult, ChatMessage};
use auth::{AuthSession, AuthUser, LoginInput, ManagedUser, RegisterInput};
use config::AIConfigFile;
use db::{Db, Entry};

/// 注册本地账号并自动登录；密码只以加盐哈希形式保存。
#[tauri::command]
fn register_user(
    state: tauri::State<'_, Db>,
    name: String,
    email: String,
    password: String,
) -> Result<AuthSession, String> {
    auth::register(
        &state,
        RegisterInput {
            name,
            email,
            password,
        },
    )
}

/// 邮箱密码登录，返回可持久化的随机会话 token。
#[tauri::command]
fn login_user(
    state: tauri::State<'_, Db>,
    email: String,
    password: String,
) -> Result<AuthSession, String> {
    auth::login(&state, LoginInput { email, password })
}

/// 退出登录并吊销当前 token。
#[tauri::command]
fn logout_user(state: tauri::State<'_, Db>, token: String) -> Result<(), String> {
    auth::logout(&state, &token)
}

/// 启动时校验本地 token，恢复当前账号。
#[tauri::command]
fn current_user(state: tauri::State<'_, Db>, token: String) -> Result<Option<AuthUser>, String> {
    auth::current_user(&state, &token)
}

/// 管理员读取账号元数据；普通用户无法通过桌面命令绕过权限检查。
#[tauri::command]
fn admin_list_users(
    state: tauri::State<'_, Db>,
    token: String,
) -> Result<Vec<ManagedUser>, String> {
    let admin = auth::require_user(&state, &token)?;
    auth::list_users(&state, &admin)
}

/// 管理员启用 / 禁用账号；禁用时后端同时吊销目标账号的全部会话。
#[tauri::command]
fn set_user_disabled(
    state: tauri::State<'_, Db>,
    token: String,
    user_id: String,
    disabled: bool,
) -> Result<(), String> {
    let admin = auth::require_user(&state, &token)?;
    auth::set_user_disabled(&state, &admin, &user_id, disabled)
}

/// 读取当前账号 AI 配置，不存在时可使用部署级公共兜底。
#[tauri::command]
fn get_ai_config(
    state: tauri::State<'_, Db>,
    token: String,
) -> Result<Option<AIConfigFile>, String> {
    let user = auth::require_user(&state, &token)?;
    config::load_default(state.dir(), &user.id)
}

/// 保存当前账号的 AI 配置；后端校验后写入账号独立配置文件。
#[tauri::command]
fn save_ai_config(
    state: tauri::State<'_, Db>,
    token: String,
    json: String,
) -> Result<AIConfigFile, String> {
    let user = auth::require_user(&state, &token)?;
    config::save(state.dir(), &user.id, &json)
}

/// AI 对话一轮：智能体后端完整执行 agent loop（工具调用 → 执行 → 回传）。
/// 前端传入历史与当前档案，返回更新后的完整历史与入库条目锚点。
/// 智能体逻辑全部在后端，前端只负责界面与会话持久化。
#[tauri::command]
async fn ai_turn(
    config: AIConfig,
    history: Vec<ChatMessage>,
    entries: Vec<Entry>,
    token: String,
    state: tauri::State<'_, Db>,
) -> Result<AgentTurnResult, String> {
    let user = auth::require_user(&state, &token)?;
    agent::conversation::run_turn(&config, history, &entries, &user.id, &state).await
}

/// AI 简历润色：把选中的条目描述改写成简历语言（不改写数据库）
#[tauri::command]
async fn ai_polish(
    config: AIConfig,
    entries: Vec<Entry>,
    token: String,
    state: tauri::State<'_, Db>,
) -> Result<Vec<agent::polish::PolishedItem>, String> {
    auth::require_user(&state, &token)?;
    agent::polish::polish(&config, &entries).await
}

/// AI 简历生成：模型学习模板设计语言后直接输出完整 HTML。
/// templateXml 作为设计范例注入提示词；hasPhoto 决定是否需要 __PHOTO__ 占位。
#[tauri::command]
async fn ai_generate_resume(
    state: tauri::State<'_, Db>,
    token: String,
    config: AIConfig,
    entries: Vec<Entry>,
    profile: std::collections::HashMap<String, String>,
    template_xml: String,
    has_photo: bool,
    language: Option<agent::resume::ResumeLanguage>,
    instructions: Option<String>,
    reference_images: Option<Vec<String>>,
    reference_text: Option<String>,
    reference_layout: Option<String>,
    base_html: Option<String>,
) -> Result<agent::resume::GeneratedResume, String> {
    auth::require_user(&state, &token)?;
    agent::resume::generate(
        &config,
        &entries,
        &profile,
        &template_xml,
        has_photo,
        language.unwrap_or_default(),
        instructions.as_deref(),
        reference_images.as_deref().unwrap_or(&[]),
        reference_text.as_deref(),
        reference_layout.as_deref(),
        base_html.as_deref(),
    )
    .await
}

/// 通知 / 需求 → 申请书 + 材料对应关系 + 真实支撑材料 ZIP。
#[tauri::command]
async fn ai_generate_materials(
    state: tauri::State<'_, Db>,
    token: String,
    config: AIConfig,
    notice_text: String,
) -> Result<agent::materials::MaterialsResult, String> {
    let user = auth::require_user(&state, &token)?;
    agent::materials::generate(state.inner(), &user.id, &config, &notice_text).await
}

/// 查询全部成果条目（时间线数据源）
#[tauri::command]
fn list_entries(state: tauri::State<'_, Db>, token: String) -> Result<Vec<Entry>, String> {
    let user = auth::require_user(&state, &token)?;
    state.list(&user.id)
}

/// 新增一条成果（录入表单提交）
#[tauri::command]
fn create_entry(state: tauri::State<'_, Db>, token: String, entry: Entry) -> Result<(), String> {
    let user = auth::require_user(&state, &token)?;
    state.upsert(&user.id, &entry)
}

/// 更新一条成果（编辑保存，与新增共用 upsert）
#[tauri::command]
fn update_entry(state: tauri::State<'_, Db>, token: String, entry: Entry) -> Result<(), String> {
    let user = auth::require_user(&state, &token)?;
    state.upsert(&user.id, &entry)
}

/// 删除一条成果
#[tauri::command]
fn delete_entry(state: tauri::State<'_, Db>, token: String, id: String) -> Result<(), String> {
    let user = auth::require_user(&state, &token)?;
    state.delete(&user.id, &id)
}

/// 导出成果、个人信息与实际附件；时间戳由前端生成（ISO 格式）。
#[tauri::command]
fn export_backup(
    state: tauri::State<'_, Db>,
    token: String,
    exported_at: String,
) -> Result<String, String> {
    let user = auth::require_user(&state, &token)?;
    backup::export(&state, &user.id, &exported_at)
}

/// 从备份 JSON 导入，返回成果 / 材料 / 缺失材料的明确计数。
#[tauri::command]
fn import_backup(
    state: tauri::State<'_, Db>,
    token: String,
    json: String,
) -> Result<backup::ImportSummary, String> {
    let user = auth::require_user(&state, &token)?;
    backup::import(&state, &user.id, &json)
}

/// 保存证明材料（证书扫描件、PDF 等）：交给数据层落盘到数据目录
/// attachments/ 子目录，返回绝对路径，供 Entry.attachmentPath 引用。
#[tauri::command]
fn save_attachment(
    state: tauri::State<'_, Db>,
    token: String,
    file_name: String,
    data: Vec<u8>,
) -> Result<String, String> {
    let user = auth::require_user(&state, &token)?;
    state.save_attachment(&user.id, &file_name, &data)
}

/// 读取个人信息档案（简历生成器与基本信息页共用）
#[tauri::command]
fn get_profile(
    state: tauri::State<'_, Db>,
    token: String,
) -> Result<std::collections::HashMap<String, String>, String> {
    let user = auth::require_user(&state, &token)?;
    state.get_profile(&user.id)
}

/// 写入个人信息档案（整体覆盖，空字段自动剔除）
#[tauri::command]
fn set_profile(
    state: tauri::State<'_, Db>,
    token: String,
    profile: std::collections::HashMap<String, String>,
) -> Result<(), String> {
    let user = auth::require_user(&state, &token)?;
    state.set_profile(&user.id, &profile)
}

/// 列出全部 AI 技能（含禁用的，管理界面用）
#[tauri::command]
fn list_skills(state: tauri::State<'_, Db>, token: String) -> Result<Vec<db::Skill>, String> {
    let user = auth::require_user(&state, &token)?;
    state.list_skills(&user.id)
}

/// 导入 Skill 文件（JSON），返回技能名；附带知识条目同时写入公共 RAG 库。
#[tauri::command]
fn import_skill(
    state: tauri::State<'_, Db>,
    token: String,
    json: String,
) -> Result<String, String> {
    let user = auth::require_user(&state, &token)?;
    state.import_skill(&user.id, &json)
}

/// 启停当前账号的某个技能。
#[tauri::command]
fn toggle_skill(
    state: tauri::State<'_, Db>,
    token: String,
    name: String,
    enabled: bool,
) -> Result<(), String> {
    let user = auth::require_user(&state, &token)?;
    state.set_skill_enabled(&user.id, &name, enabled)
}

/// 删除当前账号的某个技能。
#[tauri::command]
fn delete_skill(state: tauri::State<'_, Db>, token: String, name: String) -> Result<(), String> {
    let user = auth::require_user(&state, &token)?;
    state.delete_skill(&user.id, &name)
}

/// 读取当前账号附件字节，禁止通过其他账号的路径读取文件。
#[tauri::command]
fn read_attachment(
    state: tauri::State<'_, Db>,
    token: String,
    path: String,
) -> Result<Vec<u8>, String> {
    let user = auth::require_user(&state, &token)?;
    state.read_attachment(&user.id, &path)
}

/// 解析 Excel 成绩表为二维字符串网格（自由导入：智能体提炼汇总指标与优势科目）
#[tauri::command]
fn parse_excel(
    state: tauri::State<'_, Db>,
    token: String,
    data: Vec<u8>,
) -> Result<Vec<Vec<String>>, String> {
    auth::require_user(&state, &token)?;
    importer::parse_excel(&data)
}

/// 提取 PDF / DOCX / TXT / MD 正文；只返回文本，不创建档案或证明材料。
#[tauri::command]
fn parse_document(
    state: tauri::State<'_, Db>,
    token: String,
    file_name: String,
    data: Vec<u8>,
) -> Result<String, String> {
    auth::require_user(&state, &token)?;
    importer::parse_document(&file_name, &data)
}

/// 应用入口：初始化数据层 → 注册命令 → 启动事件循环
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // 数据库落在系统应用数据目录（如 C:\Users\<name>\AppData\Roaming\com.cvvault.app）
            let data_dir = app.path().app_data_dir().expect("无法解析应用数据目录");
            let db = Db::open(&data_dir).expect("初始化数据库失败");
            // RAG 种子语料幂等写入（按 title 覆盖，更新语料只需改 rag.rs）
            rag::seed(&db).expect("初始化知识库失败");
            // 首次安装保持空档案；演示数据只能由用户主动导入备份。
            app.manage(db);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            register_user,
            login_user,
            logout_user,
            current_user,
            admin_list_users,
            set_user_disabled,
            list_entries,
            create_entry,
            update_entry,
            delete_entry,
            export_backup,
            import_backup,
            save_attachment,
            get_profile,
            set_profile,
            ai_turn,
            ai_polish,
            ai_generate_resume,
            ai_generate_materials,
            get_ai_config,
            save_ai_config,
            list_skills,
            import_skill,
            toggle_skill,
            delete_skill,
            read_attachment,
            parse_excel,
            parse_document
        ])
        .run(tauri::generate_context!())
        .expect("启动 Tauri 应用失败");
}
