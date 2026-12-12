//! 本地账号与会话：注册、登录、退出和 token 校验。
//!
//! 账号逻辑独立于此模块，数据库只负责提供连接。密码不明文落库，
//! 使用随机 salt + SHA-256；token 由操作系统随机数生成。
//! 所有个人数据接口均须通过 token 解析 user_id，数据库查询再按该 id 隔离。
//! 该方案适用于本机或私有服务端多人使用；公网部署仍需另行配置 HTTPS、
//! 限流等基础设施。

use crate::db::Db;
use crate::timeutil::now_iso;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 账号公开信息；密码哈希与 salt 永远不会返回前端。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: String,
    pub name: String,
    pub email: String,
    /// 由服务端环境变量按邮箱实时计算，前端不能自行声明管理员身份。
    pub is_admin: bool,
}

/// 管理员可见的账号元数据；不包含密码、个人成果、附件或 AI 配置。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ManagedUser {
    pub id: String,
    pub name: String,
    pub email: String,
    pub created_at: String,
    pub disabled_at: Option<String>,
    pub is_admin: bool,
}

/// 登录 / 注册成功的统一产物：持久化 token + 当前账号。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AuthSession {
    pub token: String,
    pub user: AuthUser,
}

#[derive(Debug, Deserialize)]
pub struct RegisterInput {
    pub name: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginInput {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct TokenInput {
    pub token: String,
}

/// 幂等建表；旧版本数据库启动时自动补齐。
pub(crate) fn init(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS users (
            id            TEXT PRIMARY KEY,
            name          TEXT NOT NULL,
            email         TEXT NOT NULL UNIQUE,
            password_salt TEXT NOT NULL,
            password_hash TEXT NOT NULL,
            created_at    TEXT NOT NULL,
            disabled_at   TEXT
        );
        CREATE TABLE IF NOT EXISTS sessions (
            token      TEXT PRIMARY KEY,
            user_id    TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_sessions_user_id ON sessions(user_id);",
    )
    .map_err(|e| format!("初始化账号表失败: {e}"))?;
    if !crate::db::has_column(conn, "users", "disabled_at")? {
        conn.execute("ALTER TABLE users ADD COLUMN disabled_at TEXT", [])
            .map_err(|e| format!("迁移账号禁用状态失败: {e}"))?;
    }
    Ok(())
}

/// 生成指定字节数的随机十六进制字符串（salt / user id / session token 共用）。
fn random_hex(byte_len: usize) -> Result<String, String> {
    let mut bytes = vec![0u8; byte_len];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("无法生成安全随机数: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// 对 salt 与密码做带域分离的哈希，避免和其他用途的 SHA-256 混用。
fn password_hash(salt: &str, password: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"cv-vault-local-auth-v1\0");
    hasher.update(salt.as_bytes());
    hasher.update(b"\0");
    hasher.update(password.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 统一邮箱格式，避免大小写差异造成重复账号。
fn normalize_email(email: &str) -> Result<String, String> {
    let email = email.trim().to_lowercase();
    let mut parts = email.split('@');
    let local = parts.next().unwrap_or_default();
    let domain = parts.next().unwrap_or_default();
    if local.is_empty() || domain.is_empty() || parts.next().is_some() {
        return Err("请输入有效的邮箱地址".to_string());
    }
    Ok(email)
}

fn validate_password(password: &str) -> Result<(), String> {
    let length = password.chars().count();
    if !(8..=72).contains(&length) {
        return Err("密码长度需为 8～72 个字符".to_string());
    }
    Ok(())
}

fn configured_admin_email(email: &str, configured: &str) -> bool {
    let email = email.trim().to_lowercase();
    configured
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .any(|value| value.eq_ignore_ascii_case(&email))
}

/// 管理员邮箱使用逗号分隔，例如：CVVAULT_ADMIN_EMAILS=admin@example.com,owner@example.com。
/// 不保存默认密码，也不要求修改注册流程；账号仍须正常注册并通过密码校验。
pub fn is_admin_email(email: &str) -> bool {
    std::env::var("CVVAULT_ADMIN_EMAILS")
        .map(|configured| configured_admin_email(email, &configured))
        .unwrap_or(false)
}

fn auth_user(id: String, name: String, email: String) -> AuthUser {
    let is_admin = is_admin_email(&email);
    AuthUser {
        id,
        name,
        email,
        is_admin,
    }
}

pub fn ensure_admin(user: &AuthUser) -> Result<(), String> {
    if user.is_admin {
        Ok(())
    } else {
        Err("需要管理员权限".to_string())
    }
}

/// 创建一条持久会话，重启应用后仍可凭 token 恢复登录。
fn create_session(db: &Db, user: AuthUser) -> Result<AuthSession, String> {
    // 无账号的旧版共享数据由首个成功注册 / 登录的账号认领。
    // 对正常账号该操作不会匹配任何行。
    db.claim_legacy_data(&user.id)?;
    let token = random_hex(32)?;
    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO sessions (token, user_id, created_at) VALUES (?1, ?2, ?3)",
            params![token, user.id, now_iso()],
        )
        .map_err(|e| format!("创建登录会话失败: {e}"))?;
        Ok(())
    })?;
    Ok(AuthSession { token, user })
}

/// 注册并自动登录。姓名与邮箱随后用于预填个人信息，减少重复录入。
pub fn register(db: &Db, input: RegisterInput) -> Result<AuthSession, String> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 30 {
        return Err("姓名需为 1～30 个字符".to_string());
    }
    let email = normalize_email(&input.email)?;
    validate_password(&input.password)?;

    let exists: Option<String> = db.with_conn(|conn| {
        conn.query_row(
            "SELECT id FROM users WHERE email = ?1",
            params![email],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    })?;
    if exists.is_some() {
        return Err("该邮箱已注册，请直接登录".to_string());
    }

    let user = auth_user(random_hex(16)?, name.to_string(), email);
    let salt = random_hex(16)?;
    let hash = password_hash(&salt, &input.password);
    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO users (id, name, email, password_salt, password_hash, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![user.id, user.name, user.email, salt, hash, now_iso()],
        )
        .map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                "该邮箱已注册，请直接登录".to_string()
            } else {
                format!("注册失败: {e}")
            }
        })?;
        Ok(())
    })?;
    create_session(db, user)
}

/// 邮箱 + 密码登录；账号不存在与密码错误返回同一提示，避免暴露账号是否存在。
pub fn login(db: &Db, input: LoginInput) -> Result<AuthSession, String> {
    let email = normalize_email(&input.email)?;
    validate_password(&input.password)?;
    let row = db.with_conn(|conn| {
        conn.query_row(
            "SELECT id, name, email, password_salt, password_hash, disabled_at
             FROM users WHERE email = ?1",
            params![email],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    })?;
    let Some((id, name, email, salt, expected_hash, disabled_at)) = row else {
        return Err("邮箱或密码错误".to_string());
    };
    if password_hash(&salt, &input.password) != expected_hash {
        return Err("邮箱或密码错误".to_string());
    }
    if disabled_at.is_some() {
        return Err("账号已被禁用，请联系管理员".to_string());
    }
    create_session(db, auth_user(id, name, email))
}

/// 退出登录：使当前 token 立即失效；重复退出也视为成功。
pub fn logout(db: &Db, token: &str) -> Result<(), String> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM sessions WHERE token = ?1", params![token])
            .map_err(|e| format!("退出登录失败: {e}"))?;
        Ok(())
    })
}

/// 启动时恢复登录：无效 / 已退出的 token 返回 None，由前端清理。
pub fn current_user(db: &Db, token: &str) -> Result<Option<AuthUser>, String> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT u.id, u.name, u.email
             FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.token = ?1 AND u.disabled_at IS NULL",
            params![token],
            |row| Ok(auth_user(row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())
    })
}

/// 管理员读取账号列表。调用者必须先通过 require_user 取得可信的 admin。
pub fn list_users(db: &Db, admin: &AuthUser) -> Result<Vec<ManagedUser>, String> {
    ensure_admin(admin)?;
    db.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, email, created_at, disabled_at
                 FROM users ORDER BY created_at, id",
            )
            .map_err(|e| format!("查询用户列表失败: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let email = row.get::<_, String>(2)?;
                Ok(ManagedUser {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    is_admin: is_admin_email(&email),
                    email,
                    created_at: row.get(3)?,
                    disabled_at: row.get(4)?,
                })
            })
            .map_err(|e| format!("查询用户列表失败: {e}"))?;
        let mut users = Vec::new();
        for row in rows {
            users.push(row.map_err(|e| format!("读取用户列表失败: {e}"))?);
        }
        Ok(users)
    })
}

/// 启用 / 禁用账号。禁用时在同一事务中吊销该账号的全部会话。
pub fn set_user_disabled(
    db: &Db,
    admin: &AuthUser,
    user_id: &str,
    disabled: bool,
) -> Result<(), String> {
    ensure_admin(admin)?;
    let target_email = db
        .with_conn(|conn| {
            conn.query_row(
                "SELECT email FROM users WHERE id = ?1",
                params![user_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| format!("查询目标账号失败: {e}"))
        })?
        .ok_or_else(|| "目标账号不存在".to_string())?;
    if disabled && admin.id == user_id {
        return Err("不能禁用当前登录的管理员账号".to_string());
    }
    if disabled && is_admin_email(&target_email) {
        return Err("不能通过用户管理页禁用管理员账号".to_string());
    }

    db.with_conn_mut(|conn| {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let disabled_at = disabled.then(now_iso);
        tx.execute(
            "UPDATE users SET disabled_at = ?1 WHERE id = ?2",
            params![disabled_at, user_id],
        )
        .map_err(|e| format!("更新账号状态失败: {e}"))?;
        if disabled {
            tx.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])
                .map_err(|e| format!("吊销账号会话失败: {e}"))?;
        }
        tx.commit().map_err(|e| format!("保存账号状态失败: {e}"))
    })
}

/// 个人数据命令 / REST 的统一鉴权入口；无效、已退出或已禁用 token 不得访问档案。
pub fn require_user(db: &Db, token: &str) -> Result<AuthUser, String> {
    if token.trim().is_empty() {
        return Err("请先登录后再访问个人档案".to_string());
    }
    current_user(db, token)?.ok_or_else(|| "登录已失效，请重新登录".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDir(PathBuf);

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_db(name: &str) -> (TestDir, Db) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("auth-{name}-{}-{nonce}", std::process::id()));
        let dir = TestDir(path);
        let db = Db::open(&dir.0).unwrap();
        (dir, db)
    }

    fn register(db: &Db, name: &str, email: &str) -> AuthSession {
        crate::auth::register(
            db,
            RegisterInput {
                name: name.to_string(),
                email: email.to_string(),
                password: "password-123".to_string(),
            },
        )
        .unwrap()
    }

    #[test]
    fn admin_email_configuration_is_case_insensitive() {
        let configured = " owner@example.com, ADMIN@example.com ";
        assert!(configured_admin_email("admin@example.com", configured));
        assert!(configured_admin_email("OWNER@example.com", configured));
        assert!(!configured_admin_email("user@example.com", configured));
        assert!(!configured_admin_email("admin@example.com", ""));
    }

    #[test]
    fn admin_can_list_and_toggle_accounts_but_cannot_disable_self() {
        let (_dir, db) = test_db("admin-toggle");
        let admin_session = register(&db, "管理员", "admin@example.com");
        let user_session = register(&db, "普通用户", "user@example.com");
        let mut admin = admin_session.user.clone();
        // 环境变量解析由独立测试覆盖；这里直接构造已通过鉴权的管理员上下文。
        admin.is_admin = true;

        assert!(list_users(&db, &user_session.user).is_err());
        assert_eq!(list_users(&db, &admin).unwrap().len(), 2);
        assert!(set_user_disabled(&db, &admin, &admin.id, true).is_err());

        set_user_disabled(&db, &admin, &user_session.user.id, true).unwrap();
        assert!(require_user(&db, &user_session.token).is_err());
        let session_count = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM sessions WHERE user_id = ?1",
                    params![user_session.user.id],
                    |row| row.get::<_, i64>(0),
                )
                .map_err(|e| e.to_string())
            })
            .unwrap();
        assert_eq!(session_count, 0);
        assert!(login(
            &db,
            LoginInput {
                email: "user@example.com".to_string(),
                password: "password-123".to_string(),
            },
        )
        .is_err());
        let users = list_users(&db, &admin).unwrap();
        assert!(users
            .iter()
            .find(|user| user.id == user_session.user.id)
            .unwrap()
            .disabled_at
            .is_some());

        set_user_disabled(&db, &admin, &user_session.user.id, false).unwrap();
        let restored = login(
            &db,
            LoginInput {
                email: "user@example.com".to_string(),
                password: "password-123".to_string(),
            },
        )
        .unwrap();
        assert_eq!(restored.user.id, user_session.user.id);
    }

    #[test]
    fn existing_user_table_is_migrated_with_disabled_state() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE users (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                email TEXT NOT NULL UNIQUE,
                password_salt TEXT NOT NULL,
                password_hash TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
        )
        .unwrap();
        init(&conn).unwrap();
        assert!(crate::db::has_column(&conn, "users", "disabled_at").unwrap());
    }
}
