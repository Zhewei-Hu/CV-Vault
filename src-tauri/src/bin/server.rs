//! 独立 HTTP 服务端：网页端与手机端的共用后端。
//!
//! 桌面端（Tauri）通过命令直接调用 Rust；本服务把同样的能力以 REST 暴露：
//! - 成果条目的增删查改 / 备份导入导出 / 证明材料上传
//! - POST /api/ai_turn：完整的智能体回路（RAG + function calling）
//! - 静态托管 dist/（生产模式下手机浏览器直接访问本服务即可）
//!
//! 数据目录默认 ./data（可用 CVVAULT_DATA_DIR 覆盖），
//! 静态目录默认 ./dist（可用 CVVAULT_DIST 覆盖），监听 0.0.0.0:1421。

use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use cv_vault::agent::{AIConfig, AgentTurnResult, ChatMessage};
use cv_vault::auth::{AuthSession, AuthUser, LoginInput, ManagedUser, RegisterInput, TokenInput};
use cv_vault::backup::ImportSummary;
use cv_vault::config::AIConfigFile;
use cv_vault::db::{Db, Entry, Skill};
use cv_vault::rag;
use cv_vault::timeutil::now_iso;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::cors::CorsLayer;

/// 服务监听地址：0.0.0.0 让手机等局域网设备可直接访问
const BIND_ADDR: &str = "0.0.0.0:1421";

/// 共享状态：数据库句柄（含数据目录）+ 前端静态产物目录
struct AppState {
    db: Db,
    dist: PathBuf,
}

// ---------- REST 接口 ----------

/// 健康检查：前端用它判断是否处于「服务端模式」
async fn health() -> &'static str {
    "ok"
}

/// 除注册 / 登录 / 健康检查外，个人与 AI 接口都必须携带 Bearer token。
/// user_id 只从服务端会话表解析，绝不接受前端直接指定账号。
fn authenticated_user(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<AuthUser, (StatusCode, String)> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                "请先登录后再访问个人档案".to_string(),
            )
        })?;
    cv_vault::auth::current_user(&state.db, token)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                "登录已失效，请重新登录".to_string(),
            )
        })
}

/// 注册并自动登录（与桌面 register_user 命令共用实现）。
/// 显式映射 HTTP 状态：String 直接作为 Err 会被 axum 当成 200 文本响应。
async fn register(
    State(state): State<Arc<AppState>>,
    Json(input): Json<RegisterInput>,
) -> Result<Json<AuthSession>, (StatusCode, String)> {
    cv_vault::auth::register(&state.db, input)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

/// 邮箱密码登录；认证失败使用 401，前端才能进入错误提示分支。
async fn login(
    State(state): State<Arc<AppState>>,
    Json(input): Json<LoginInput>,
) -> Result<Json<AuthSession>, (StatusCode, String)> {
    cv_vault::auth::login(&state.db, input)
        .map(Json)
        .map_err(|e| (StatusCode::UNAUTHORIZED, e))
}

/// 退出并吊销 token；返回 JSON null，与前端统一响应解析保持一致
async fn logout(
    State(state): State<Arc<AppState>>,
    Json(input): Json<TokenInput>,
) -> Result<Json<()>, (StatusCode, String)> {
    cv_vault::auth::logout(&state.db, &input.token)
        .map(|_| Json(()))
        .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

/// 校验持久 token，恢复当前账号
async fn current_user(
    State(state): State<Arc<AppState>>,
    Json(input): Json<TokenInput>,
) -> Result<Json<Option<AuthUser>>, (StatusCode, String)> {
    cv_vault::auth::current_user(&state.db, &input.token)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

#[derive(Deserialize)]
struct AdminStatusInput {
    disabled: bool,
}

/// 管理员读取账号元数据，不返回密码哈希或任何个人档案内容。
async fn admin_list_users(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<ManagedUser>>, (StatusCode, String)> {
    let admin = authenticated_user(&state, &headers)?;
    cv_vault::auth::ensure_admin(&admin).map_err(|e| (StatusCode::FORBIDDEN, e))?;
    cv_vault::auth::list_users(&state.db, &admin)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// 管理员启用 / 禁用账号；禁用后目标账号的既有 token 立即失效。
async fn set_user_disabled(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
    Json(input): Json<AdminStatusInput>,
) -> Result<StatusCode, (StatusCode, String)> {
    let admin = authenticated_user(&state, &headers)?;
    cv_vault::auth::ensure_admin(&admin).map_err(|e| (StatusCode::FORBIDDEN, e))?;
    cv_vault::auth::set_user_disabled(&state.db, &admin, &user_id, input.disabled)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(StatusCode::OK)
}

/// 读取 AI 接口配置文件（与桌面命令同一实现），不存在返回 null
async fn get_ai_config(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Option<AIConfigFile>>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    let cfg = cv_vault::config::load_default(state.db.dir(), &user.id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(cfg))
}

/// 保存设置页提交的 AI 配置，由后端统一校验并落盘。
async fn save_ai_config(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: String,
) -> Result<Json<AIConfigFile>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    cv_vault::config::save(state.db.dir(), &user.id, &body)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

/// 查询当前账号的全部成果条目。
async fn list_entries(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<Entry>>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .list(&user.id)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// 新增 / 更新共用（upsert 语义，与 Tauri 命令一致）
async fn upsert_entry(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(entry): Json<Entry>,
) -> Result<StatusCode, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .upsert(&user.id, &entry)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(StatusCode::OK)
}

/// 按 id 删除
async fn delete_entry(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .delete(&user.id, &id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(StatusCode::OK)
}

/// 导出当前账号完整备份（成果、个人信息与实际附件）。
async fn export_backup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<String, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    cv_vault::backup::export(&state.db, &user.id, &now_iso())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// 读取个人信息档案（键值映射）
async fn get_profile(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<std::collections::HashMap<String, String>>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .get_profile(&user.id)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// 写入个人信息档案（整体覆盖）
async fn set_profile(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(profile): Json<std::collections::HashMap<String, String>>,
) -> Result<Json<()>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .set_profile(&user.id, &profile)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(()))
}

/// 从备份 JSON 导入，返回成果 / 材料 / 缺失材料的明确计数。
async fn import_backup(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: String,
) -> Result<Json<ImportSummary>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    cv_vault::backup::import(&state.db, &user.id, &body)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))
}

/// 证明材料上传负载：文件名 + 字节数组（JSON number 数组）
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentPayload {
    file_name: String,
    data: Vec<u8>,
}

/// 保存证明材料：交给数据层落盘（与桌面命令同一实现），返回绝对路径
async fn save_attachment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<AttachmentPayload>,
) -> Result<Json<String>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    let path = state
        .db
        .save_attachment(&user.id, &payload.file_name, &payload.data)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(path))
}

/// AI 对话请求体：与 Tauri ai_turn 命令参数一致
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AITurnRequest {
    config: AIConfig,
    history: Vec<ChatMessage>,
    entries: Vec<Entry>,
}

/// AI 对话一轮：完整智能体回路（与桌面端同一实现）
async fn ai_turn(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AITurnRequest>,
) -> Result<Json<AgentTurnResult>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    let result = cv_vault::agent::conversation::run_turn(
        &req.config,
        req.history,
        &req.entries,
        &user.id,
        &state.db,
    )
    .await
    .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(result))
}

/// AI 简历润色请求体：配置 + 待润色的条目
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AIPolishRequest {
    config: AIConfig,
    entries: Vec<Entry>,
}

/// AI 简历润色：返回 id → 润色后描述 的列表（与桌面端同一实现）
async fn ai_polish(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AIPolishRequest>,
) -> Result<Json<Vec<cv_vault::agent::polish::PolishedItem>>, (StatusCode, String)> {
    authenticated_user(&state, &headers)?;
    let items = cv_vault::agent::polish::polish(&req.config, &req.entries)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(items))
}

/// AI 简历生成请求体：配置 + 档案 + 选中条目 + 模板范例 + 是否有照片
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AIResumeRequest {
    config: AIConfig,
    entries: Vec<Entry>,
    profile: std::collections::HashMap<String, String>,
    template_xml: String,
    has_photo: bool,
    #[serde(default)]
    language: cv_vault::agent::resume::ResumeLanguage,
    #[serde(default)]
    instructions: Option<String>,
    #[serde(default)]
    reference_images: Vec<String>,
    #[serde(default)]
    reference_text: Option<String>,
    #[serde(default)]
    reference_layout: Option<String>,
    #[serde(default)]
    base_html: Option<String>,
}

/// AI 简历生成：模型学习模板设计语言后直接输出完整 HTML（与桌面端同一实现）
async fn ai_generate_resume(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AIResumeRequest>,
) -> Result<Json<cv_vault::agent::resume::GeneratedResume>, (StatusCode, String)> {
    authenticated_user(&state, &headers)?;
    let result = cv_vault::agent::resume::generate(
        &req.config,
        &req.entries,
        &req.profile,
        &req.template_xml,
        req.has_photo,
        req.language,
        req.instructions.as_deref(),
        &req.reference_images,
        req.reference_text.as_deref(),
        req.reference_layout.as_deref(),
        req.base_html.as_deref(),
    )
    .await
    .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(result))
}

/// 材料申请只提交配置与通知；档案和附件统一读取当前账号的数据。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AIMaterialsRequest {
    config: AIConfig,
    notice_text: String,
}

async fn ai_generate_materials(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AIMaterialsRequest>,
) -> Result<Json<cv_vault::agent::materials::MaterialsResult>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    let result =
        cv_vault::agent::materials::generate(&state.db, &user.id, &req.config, &req.notice_text)
            .await
            .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(result))
}

// ---------- AI 技能（Skill）管理 ----------

/// 列出当前账号全部技能（含禁用的）。
async fn list_skills(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<Skill>>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .list_skills(&user.id)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// 导入 Skill 文件（请求体为 JSON 字符串），返回技能名
async fn import_skill(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: String,
) -> Result<Json<String>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    let name = state
        .db
        .import_skill(&user.id, &body)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(name))
}

/// 启停技能负载：enabled 布尔开关
#[derive(Deserialize)]
struct SkillToggle {
    enabled: bool,
}

/// 启停某个技能
async fn toggle_skill(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(toggle): Json<SkillToggle>,
) -> Result<StatusCode, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .set_skill_enabled(&user.id, &name, toggle.enabled)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(StatusCode::OK)
}

/// 删除某个技能
async fn delete_skill(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    state
        .db
        .delete_skill(&user.id, &name)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(StatusCode::OK)
}

/// 附件读取负载：绝对路径（仅限 attachments 目录内）
#[derive(Deserialize)]
struct AttachmentRead {
    path: String,
}

/// 读取附件字节（简历照片 / 证明材料预览），JSON number 数组返回
async fn read_attachment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AttachmentRead>,
) -> Result<Json<Vec<u8>>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    let data = state
        .db
        .read_attachment(&user.id, &req.path)
        .map_err(|e| (StatusCode::NOT_FOUND, e))?;
    Ok(Json(data))
}

/// 附件内容查询：浏览器预览直接使用该 URL，避免 base64 编解码。
#[derive(Deserialize)]
struct AttachmentQuery {
    path: String,
}

/// 根据文件头识别常见图片，扩展名只作为兜底，避免改名后 MIME 错误。
fn attachment_mime(path: &str, bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return "image/jpeg";
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']) {
        return "image/png";
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp";
    }
    if bytes.starts_with(b"GIF8") {
        return "image/gif";
    }
    if bytes.starts_with(b"%PDF-") {
        return "application/pdf";
    }
    match std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// 以正确 Content-Type 返回附件内容；路径仍由 Db 限制在 attachments 内。
async fn attachment_content(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(req): Query<AttachmentQuery>,
) -> Result<Response, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers)?;
    let data = state
        .db
        .read_attachment(&user.id, &req.path)
        .map_err(|e| (StatusCode::NOT_FOUND, e))?;
    let mime = attachment_mime(&req.path, &data);
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, max-age=3600"),
        ],
        data,
    )
        .into_response())
}

/// 文件解析负载：文件名与字节数组（普通文档还需要扩展名）。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocumentPayload {
    file_name: String,
    data: Vec<u8>,
}

/// 解析 Excel 成绩表为二维字符串网格（与桌面命令同一实现）。
async fn parse_excel(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<DocumentPayload>,
) -> Result<Json<Vec<Vec<String>>>, (StatusCode, String)> {
    authenticated_user(&state, &headers)?;
    let grid = cv_vault::importer::parse_excel(&payload.data)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    Ok(Json(grid))
}

/// 提取普通文档正文，供 AI 阅读；不自动保存为证明材料。
async fn parse_document(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<DocumentPayload>,
) -> Result<Json<String>, (StatusCode, String)> {
    authenticated_user(&state, &headers)?;
    let text = cv_vault::importer::parse_document(&payload.file_name, &payload.data)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    Ok(Json(text))
}

// ---------- 静态托管（生产模式：直接服务 dist/） ----------

/// 按扩展名推断 MIME，覆盖前端构建产物的常见类型
fn mime_of(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        // PDF.js worker 等 Vite 产物可能使用 .mjs；模块脚本必须返回 JavaScript MIME。
        Some("mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json; charset=utf-8",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// SPA 静态托管：命中文件则返回文件，否则回退到 index.html。
/// 拒绝路径穿越（..），只允许 ASCII 安全字符。
async fn static_handler(State(state): State<Arc<AppState>>, uri: Uri) -> Response {
    let raw = uri.path().trim_start_matches('/');
    let rel = if raw.is_empty() { "index.html" } else { raw };
    // 路径穿越防护
    if rel.contains("..") {
        return (StatusCode::BAD_REQUEST, "bad path").into_response();
    }
    let mut path = state.dist.join(rel);
    if !path.is_file() {
        path = state.dist.join("index.html");
    }
    match std::fs::read(&path) {
        Ok(bytes) => {
            let mime = mime_of(&path);
            ([(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            "前端产物未找到：请先运行 npm run build 生成 dist/",
        )
            .into_response(),
    }
}

#[tokio::main]
async fn main() {
    // 数据与静态目录：可用环境变量覆盖，默认跟随工作目录
    let data_dir = std::env::var("CVVAULT_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./data"));
    let dist = std::env::var("CVVAULT_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./dist"));

    let db = Db::open(&data_dir).expect("初始化数据库失败");
    // RAG 种子语料幂等写入（与桌面端同一语料）
    rag::seed(&db).expect("初始化知识库失败");
    // 首次启动保持空档案；演示数据只能由用户主动导入备份。

    let state = Arc::new(AppState { db, dist });

    // Capacitor 的本地 WebView 来源与浏览器同源访问分离处理。
    // 额外生产域名可用逗号分隔的 CVVAULT_CORS_ORIGINS 注入。
    let mut allowed_origins = vec![
        "capacitor://localhost".parse::<HeaderValue>().unwrap(),
        "ionic://localhost".parse::<HeaderValue>().unwrap(),
        "http://localhost".parse::<HeaderValue>().unwrap(),
        "https://localhost".parse::<HeaderValue>().unwrap(),
        "http://localhost:1420".parse::<HeaderValue>().unwrap(),
        "http://127.0.0.1:1420".parse::<HeaderValue>().unwrap(),
        "http://47.114.43.238".parse::<HeaderValue>().unwrap(),
    ];
    if let Ok(extra) = std::env::var("CVVAULT_CORS_ORIGINS") {
        for origin in extra
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            allowed_origins.push(origin.parse::<HeaderValue>().expect("无效的 CORS Origin"));
        }
    }
    let cors = CorsLayer::new()
        .allow_origin(allowed_origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT]);

    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/register", post(register))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/me", post(current_user))
        .route("/api/admin/users", get(admin_list_users))
        .route("/api/admin/users/{id}", put(set_user_disabled))
        .route("/api/ai_config", get(get_ai_config).put(save_ai_config))
        .route("/api/entries", get(list_entries).post(upsert_entry))
        .route("/api/entries/{id}", delete(delete_entry).put(upsert_entry))
        .route("/api/backup", get(export_backup).post(import_backup))
        .route("/api/profile", get(get_profile).put(set_profile))
        .route("/api/attachments", post(save_attachment))
        .route("/api/ai_turn", post(ai_turn))
        .route("/api/ai_polish", post(ai_polish))
        .route("/api/ai_resume", post(ai_generate_resume))
        .route("/api/ai_materials", post(ai_generate_materials))
        .route("/api/skills", get(list_skills).post(import_skill))
        .route("/api/skills/{name}", delete(delete_skill).put(toggle_skill))
        .route("/api/attachments/read", post(read_attachment))
        .route("/api/attachments/content", get(attachment_content))
        .route("/api/parse_excel", post(parse_excel))
        .route("/api/parse_document", post(parse_document))
        .fallback(static_handler)
        // 含多份附件的备份仍走 JSON；与前端 128MB 导入上限保持一致。
        .layer(DefaultBodyLimit::max(128 * 1024 * 1024))
        .layer(cors)
        .with_state(state);

    // 默认仍使用 1421；隔离测试或端口冲突时可用 CVVAULT_BIND_ADDR 覆盖。
    let bind_addr = std::env::var("CVVAULT_BIND_ADDR").unwrap_or_else(|_| BIND_ADDR.to_string());
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("端口被占用或无法绑定");
    println!("履历保险库服务端已启动：http://{bind_addr}");
    println!("网页端 / 手机端请使用本机 IP 与对应端口访问完整功能");
    axum::serve(listener, app).await.expect("服务端运行失败");
}

#[cfg(test)]
mod tests {
    use super::mime_of;
    use std::path::Path;

    #[test]
    fn serves_pdfjs_mjs_worker_as_javascript() {
        assert_eq!(
            mime_of(Path::new("pdf.worker.min.mjs")),
            "text/javascript; charset=utf-8"
        );
    }
}
