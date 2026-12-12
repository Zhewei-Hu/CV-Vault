//! SQLite 数据层：成果条目的建表、增删改查、备份导入导出。
//!
//! 设计原则：所有 SQL 和序列化细节收敛在本模块，
//! lib.rs 只做 Tauri 装配，保持分层清晰。

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 成果条目模型，与前端 `src/types.ts` 中的 `Entry` 一一对应。
/// 字段命名使用 camelCase 序列化，保证两端 JSON 结构完全一致。
/// 核心列保持稳定，不定结构的数据（成绩表明细等）进 extras 弹性字段。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// 主键，由前端生成（时间戳 + 随机串）
    pub id: String,
    /// 类别：course / competition / research / project / volunteer / certificate / internship
    pub category: String,
    pub title: String,
    /// ISO 日期（必填）
    pub start_date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
    /// 级别：校级 / 省级 / 国家级 / 国际级
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// 标签列表，库中存储为 JSON 字符串
    #[serde(default)]
    pub tags: Vec<String>,
    /// 证明文件本地路径
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_path: Option<String>,
    /// 弹性扩展字段（JSON）：不确定结构的数据放这里，
    /// 如成绩表来源 / 原始邮件摘要 / 任意键值，核心列不被污染
    #[serde(default)]
    pub extras: serde_json::Value,
    pub created_at: String,
}

/// RAG 知识条目：证书 / 竞赛时间规律等「事实型语料」。
/// 智能体按关键词检索后注入提示词，替代模型不可靠的训练记忆。
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Knowledge {
    pub id: i64,
    pub title: String,
    pub content: String,
    /// 检索关键词，逗号分隔（如「四六级,六级,CET」）
    pub keywords: String,
}

/// 数据库连接句柄。SQLite 连接不可跨线程共享，用 Mutex 包裹后注册为 Tauri State。
/// dir 保留数据目录路径，证明材料附件落在其 attachments/ 子目录。
pub struct Db {
    conn: Mutex<Connection>,
    dir: PathBuf,
}

/// 个人成果按账号隔离。复合主键允许不同账号从同一备份导入相同条目 id，
/// 而不会互相覆盖。空 user_id 仅用于等待首个账号认领的旧版共享数据。
const CREATE_TABLE: &str = "
CREATE TABLE IF NOT EXISTS entries (
    user_id         TEXT NOT NULL,
    id              TEXT NOT NULL,
    category        TEXT NOT NULL,
    title           TEXT NOT NULL,
    start_date      TEXT NOT NULL,
    end_date        TEXT,
    level           TEXT,
    description     TEXT,
    tags_json       TEXT NOT NULL DEFAULT '[]',
    attachment_path TEXT,
    created_at      TEXT NOT NULL,
    extras_json     TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (user_id, id)
);";

/// 列顺序固定，INSERT / UPDATE / SELECT 共用。
const COLUMNS: &str = "id, category, title, start_date, end_date, level,
     description, tags_json, attachment_path, created_at, extras_json";

fn entry_from_row(row: &Row) -> rusqlite::Result<Entry> {
    let tags_json: String = row.get(7)?;
    let extras_json: String = row.get(10)?;
    Ok(Entry {
        id: row.get(0)?,
        category: row.get(1)?,
        title: row.get(2)?,
        start_date: row.get(3)?,
        end_date: row.get(4)?,
        level: row.get(5)?,
        description: row.get(6)?,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        attachment_path: row.get(8)?,
        created_at: row.get(9)?,
        extras: serde_json::from_str(&extras_json).unwrap_or_else(|_| serde_json::json!({})),
    })
}

/// INSERT OR REPLACE 参数序列，写入与导入共用。
fn entry_params(user_id: &str, entry: &Entry) -> Result<Vec<Box<dyn rusqlite::ToSql>>, String> {
    let tags_json = serde_json::to_string(&entry.tags).map_err(|e| e.to_string())?;
    let extras_json = serde_json::to_string(&entry.extras).map_err(|e| e.to_string())?;
    Ok(vec![
        Box::new(user_id.to_string()),
        Box::new(entry.id.clone()),
        Box::new(entry.category.clone()),
        Box::new(entry.title.clone()),
        Box::new(entry.start_date.clone()),
        Box::new(entry.end_date.clone()),
        Box::new(entry.level.clone()),
        Box::new(entry.description.clone()),
        Box::new(tags_json),
        Box::new(entry.attachment_path.clone()),
        Box::new(entry.created_at.clone()),
        Box::new(extras_json),
    ])
}

/// RAG 知识库建表：title 唯一，种子语料可幂等更新
const CREATE_KNOWLEDGE_TABLE: &str = "
CREATE TABLE IF NOT EXISTS knowledge (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    title    TEXT NOT NULL UNIQUE,
    content  TEXT NOT NULL,
    keywords TEXT NOT NULL
);";

/// 个人信息档案：每个账号一份，字段可随版本扩展。
const CREATE_PROFILE_TABLE: &str = "
CREATE TABLE IF NOT EXISTS profile (
    user_id TEXT NOT NULL,
    key     TEXT NOT NULL,
    value   TEXT NOT NULL,
    PRIMARY KEY (user_id, key)
);";

/// AI 技能表：导入的 Skill（提示词片段 + 启停开关）。
/// Skill 是用户可导入的能力扩展包，含 name / description / prompt 文本。
const CREATE_SKILLS_TABLE: &str = "
CREATE TABLE IF NOT EXISTS skills (
    user_id     TEXT NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    prompt      TEXT NOT NULL,
    enabled     INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (user_id, name)
);";

/// 附件路径与账号的绑定。旧版附件可以继续留在 attachments/ 根目录，
/// 但只有表中所属账号可以读取；新附件写入各账号独立子目录。
const CREATE_ATTACHMENTS_TABLE: &str = "
CREATE TABLE IF NOT EXISTS attachments (
    path       TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_attachments_user_id ON attachments(user_id);";

/// AI 技能：导入的能力扩展包（提示词片段 + 启停）。
/// 附带的知识条目在导入时写入 knowledge 表（RAG 复用）。
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Skill {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// 注入系统提示词的片段（技能的核心内容）
    pub prompt: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Skill 导入文件的结构（JSON），含可选的知识条目
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillImport {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub prompt: String,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub knowledge: Vec<SkillKnowledge>,
}

/// Skill 附带的知识条目（导入时写入 knowledge 表）
#[derive(Debug, Deserialize)]
pub struct SkillKnowledge {
    pub title: String,
    pub content: String,
    pub keywords: String,
}

fn table_exists(conn: &Connection, table: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        params![table],
        |row| row.get(0),
    )
    .map_err(|e| format!("检查数据表 {table} 失败: {e}"))
}

pub(crate) fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?;
    for name in names {
        if name.map_err(|e| e.to_string())? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 旧版共享档案优先归属最早注册的账号；若旧库还没有账号，则先以空
/// user_id 保留，首个注册账号创建会话时认领，绝不直接丢弃。
fn legacy_owner(conn: &Connection) -> Result<String, String> {
    conn.query_row(
        "SELECT id FROM users ORDER BY created_at, id LIMIT 1",
        [],
        |row| row.get(0),
    )
    .optional()
    .map(Option::unwrap_or_default)
    .map_err(|e| format!("读取旧档案归属账号失败: {e}"))
}

fn migrate_entries(conn: &mut Connection, owner: &str) -> Result<(), String> {
    if !table_exists(conn, "entries")? {
        conn.execute(CREATE_TABLE, [])
            .map_err(|e| format!("初始化成果表失败: {e}"))?;
        return Ok(());
    }
    if !has_column(conn, "entries", "extras_json")? {
        conn.execute(
            "ALTER TABLE entries ADD COLUMN extras_json TEXT NOT NULL DEFAULT '{}'",
            [],
        )
        .map_err(|e| format!("迁移 extras_json 列失败: {e}"))?;
    }
    if has_column(conn, "entries", "user_id")? {
        return Ok(());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("ALTER TABLE entries RENAME TO entries_legacy_v1", [])
        .map_err(|e| format!("迁移旧成果表失败: {e}"))?;
    tx.execute(CREATE_TABLE, [])
        .map_err(|e| format!("创建账号成果表失败: {e}"))?;
    let sql = format!(
        "INSERT INTO entries (user_id, {COLUMNS})
         SELECT ?1, {COLUMNS} FROM entries_legacy_v1"
    );
    tx.execute(&sql, params![owner])
        .map_err(|e| format!("迁移旧成果失败: {e}"))?;
    tx.execute("DROP TABLE entries_legacy_v1", [])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

fn migrate_profile(conn: &mut Connection, owner: &str) -> Result<(), String> {
    if !table_exists(conn, "profile")? {
        conn.execute(CREATE_PROFILE_TABLE, [])
            .map_err(|e| format!("初始化个人信息表失败: {e}"))?;
        return Ok(());
    }
    if has_column(conn, "profile", "user_id")? {
        return Ok(());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("ALTER TABLE profile RENAME TO profile_legacy_v1", [])
        .map_err(|e| format!("迁移旧个人信息表失败: {e}"))?;
    tx.execute(CREATE_PROFILE_TABLE, [])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO profile (user_id, key, value)
         SELECT ?1, key, value FROM profile_legacy_v1",
        params![owner],
    )
    .map_err(|e| format!("迁移旧个人信息失败: {e}"))?;
    tx.execute("DROP TABLE profile_legacy_v1", [])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

fn migrate_skills(conn: &mut Connection, owner: &str) -> Result<(), String> {
    if !table_exists(conn, "skills")? {
        conn.execute(CREATE_SKILLS_TABLE, [])
            .map_err(|e| format!("初始化技能表失败: {e}"))?;
        return Ok(());
    }
    if has_column(conn, "skills", "user_id")? {
        return Ok(());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("ALTER TABLE skills RENAME TO skills_legacy_v1", [])
        .map_err(|e| format!("迁移旧技能表失败: {e}"))?;
    tx.execute(CREATE_SKILLS_TABLE, [])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO skills (user_id, name, description, prompt, enabled)
         SELECT ?1, name, description, prompt, enabled FROM skills_legacy_v1",
        params![owner],
    )
    .map_err(|e| format!("迁移旧技能失败: {e}"))?;
    tx.execute("DROP TABLE skills_legacy_v1", [])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

impl Db {
    /// 在给定目录打开（不存在则创建）SQLite 数据库，并确保表结构就绪
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("无法创建数据目录: {e}"))?;
        let mut conn =
            Connection::open(dir.join("cvvault.db")).map_err(|e| format!("无法打开数据库: {e}"))?;
        crate::auth::init(&conn)?;
        let owner = legacy_owner(&conn)?;
        migrate_entries(&mut conn, &owner)?;
        migrate_profile(&mut conn, &owner)?;
        migrate_skills(&mut conn, &owner)?;
        conn.execute(CREATE_KNOWLEDGE_TABLE, [])
            .map_err(|e| format!("初始化知识表失败: {e}"))?;
        conn.execute_batch(CREATE_ATTACHMENTS_TABLE)
            .map_err(|e| format!("初始化附件归属表失败: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
            dir: dir.to_path_buf(),
        };
        db.backfill_attachment_owners()?;
        if !owner.is_empty() {
            db.migrate_legacy_config(&owner)?;
        }
        Ok(db)
    }

    /// 数据目录路径（账号配置 users/ 与附件 attachments/ 共用此目录）
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    ///  crate 内的领域模块（如 auth）通过同一连接访问 SQLite；
    /// 锁与错误转换只在这里处理，避免各模块重复实现。
    pub(crate) fn with_conn<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        f(&conn)
    }

    /// 需要事务的账号管理等操作使用可变连接，仍与其他数据库操作共用同一把锁。
    pub(crate) fn with_conn_mut<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        f(&mut conn)
    }

    /// 当前账号的全部条目，按开始时间倒序（时间线视图）。
    pub fn list(&self, user_id: &str) -> Result<Vec<Entry>, String> {
        self.with_conn(|conn| {
            let sql = format!(
                "SELECT {COLUMNS} FROM entries
                 WHERE user_id = ?1 ORDER BY start_date DESC"
            );
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![user_id], entry_from_row)
                .map_err(|e| e.to_string())?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())
        })
    }

    /// 写入或覆盖当前账号的一条成果；相同 id 也不会跨账号覆盖。
    pub fn upsert(&self, user_id: &str, entry: &Entry) -> Result<(), String> {
        self.with_conn(|conn| {
            let sql = format!(
                "INSERT INTO entries (user_id, {COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(user_id, id) DO UPDATE SET
                   category = excluded.category,
                   title = excluded.title,
                   start_date = excluded.start_date,
                   end_date = excluded.end_date,
                   level = excluded.level,
                   description = excluded.description,
                   tags_json = excluded.tags_json,
                   attachment_path = excluded.attachment_path,
                   created_at = excluded.created_at,
                   extras_json = excluded.extras_json"
            );
            let params_vec = entry_params(user_id, entry)?;
            let params_refs: Vec<&dyn rusqlite::ToSql> =
                params_vec.iter().map(|p| p.as_ref()).collect();
            conn.execute(&sql, params_refs.as_slice())
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// 用备份内容原子替换全部成果与个人信息。
    /// 账号、会话、Skill 和 RAG 知识不属于个人档案备份，因此不在此处清除。
    pub fn replace_archive(
        &self,
        user_id: &str,
        entries: &[Entry],
        profile: &std::collections::HashMap<String, String>,
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM entries WHERE user_id = ?1", params![user_id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM profile WHERE user_id = ?1", params![user_id])
            .map_err(|e| e.to_string())?;
        let sql = format!(
            "INSERT INTO entries (user_id, {COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
        );
        for entry in entries {
            let params_vec = entry_params(user_id, entry)?;
            let params_refs: Vec<&dyn rusqlite::ToSql> =
                params_vec.iter().map(|p| p.as_ref()).collect();
            tx.execute(&sql, params_refs.as_slice())
                .map_err(|e| e.to_string())?;
        }
        for (key, value) in profile {
            if value.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO profile (user_id, key, value) VALUES (?1, ?2, ?3)",
                params![user_id, key, value],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// 只删除当前账号拥有的条目。
    pub fn delete(&self, user_id: &str, id: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM entries WHERE user_id = ?1 AND id = ?2",
                params![user_id, id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// 按 id 查询当前账号单条（AI 的 update_entry 工具需要先读后改）。
    pub fn get(&self, user_id: &str, id: &str) -> Result<Option<Entry>, String> {
        self.with_conn(|conn| {
            let sql = format!("SELECT {COLUMNS} FROM entries WHERE user_id = ?1 AND id = ?2");
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let mut rows = stmt
                .query_map(params![user_id, id], entry_from_row)
                .map_err(|e| e.to_string())?;
            match rows.next() {
                Some(row) => Ok(Some(row.map_err(|e| e.to_string())?)),
                None => Ok(None),
            }
        })
    }

    /// 写入种子语料（RAG 知识库）：按 title 覆盖，启动时幂等执行
    pub fn seed_knowledge(&self, items: &[(&str, &str, &str)]) -> Result<(), String> {
        self.with_conn(|conn| {
            for (title, content, keywords) in items {
                conn.execute(
                    "INSERT OR REPLACE INTO knowledge (title, content, keywords)
                     VALUES (?1, ?2, ?3)",
                    params![title, content, keywords],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    }

    /// 取全部知识条目（检索在上层按关键词打分）
    pub fn all_knowledge(&self) -> Result<Vec<Knowledge>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, title, content, keywords FROM knowledge")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(Knowledge {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        content: row.get(2)?,
                        keywords: row.get(3)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())
        })
    }

    /// 首个账号认领无归属的旧版共享数据；正常账号数据不受影响。
    pub(crate) fn claim_legacy_data(&self, user_id: &str) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for table in ["entries", "profile", "skills", "attachments"] {
            tx.execute(
                &format!("UPDATE {table} SET user_id = ?1 WHERE user_id = ''"),
                params![user_id],
            )
            .map_err(|e| format!("认领旧版{table}数据失败: {e}"))?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        drop(conn);
        self.migrate_legacy_config(user_id)
    }

    /// 为旧版路径补充账号归属；新上传文件在保存时直接记录。
    fn backfill_attachment_owners(&self) -> Result<(), String> {
        self.with_conn(|conn| {
            let now = crate::timeutil::now_iso();
            conn.execute(
                "INSERT OR IGNORE INTO attachments (path, user_id, created_at)
                 SELECT attachment_path, user_id, ?1 FROM entries
                 WHERE attachment_path IS NOT NULL AND attachment_path <> ''",
                params![now],
            )
            .map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT OR IGNORE INTO attachments (path, user_id, created_at)
                 SELECT value, user_id, ?1 FROM profile
                 WHERE key = 'photo' AND value <> ''",
                params![now],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn user_config_path(&self, user_id: &str) -> PathBuf {
        self.dir.join("users").join(user_id).join("ai.config.json")
    }

    /// 根目录 ai.config.json 是旧版单账号配置，迁移给旧档案所属账号。
    /// CVVAULT_AI_CONFIG 指定的部署级配置不移动，仍可显式作为公共兜底。
    fn migrate_legacy_config(&self, user_id: &str) -> Result<(), String> {
        let legacy = self.dir.join("ai.config.json");
        let target = self.user_config_path(user_id);
        if !legacy.is_file() || target.exists() {
            return Ok(());
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建账号配置目录失败: {e}"))?;
        }
        std::fs::rename(&legacy, &target).map_err(|e| format!("迁移旧 AI 配置失败: {e}"))
    }

    /// 覆盖导入时只清除当前账号的附件，其他账号文件保持不变。
    pub fn clear_attachments(&self, user_id: &str) -> Result<(), String> {
        let paths = self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT path FROM attachments WHERE user_id = ?1")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![user_id], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())
        })?;
        for path in paths {
            let path = Path::new(&path);
            if path.is_file() {
                std::fs::remove_file(path).map_err(|e| format!("清除旧附件失败: {e}"))?;
            }
        }
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM attachments WHERE user_id = ?1",
                params![user_id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })?;
        std::fs::create_dir_all(self.dir.join("attachments").join(user_id))
            .map_err(|e| format!("重建账号附件目录失败: {e}"))
    }

    /// 保存到 attachments/<user_id>/，并登记路径归属，返回绝对路径。
    pub fn save_attachment(
        &self,
        user_id: &str,
        file_name: &str,
        data: &[u8],
    ) -> Result<String, String> {
        let att_dir = self.dir.join("attachments").join(user_id);
        std::fs::create_dir_all(&att_dir).map_err(|e| e.to_string())?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let safe = file_name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
        let path = att_dir.join(format!("{ts}-{safe}"));
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        let path_text = path.to_string_lossy().to_string();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attachments (path, user_id, created_at) VALUES (?1, ?2, ?3)",
                params![path_text, user_id, crate::timeutil::now_iso()],
            )
            .map_err(|e| format!("保存附件归属失败: {e}"))?;
            Ok(())
        })?;
        Ok(path_text)
    }

    /// 读取当前账号个人信息（空档案返回空映射）。
    pub fn get_profile(
        &self,
        user_id: &str,
    ) -> Result<std::collections::HashMap<String, String>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT key, value FROM profile WHERE user_id = ?1")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![user_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| e.to_string())?;
            let mut map = std::collections::HashMap::new();
            for pair in rows {
                let (k, v) = pair.map_err(|e| e.to_string())?;
                map.insert(k, v);
            }
            Ok(map)
        })
    }

    /// 原子覆盖当前账号个人信息，不清除其他账号的同名键。
    pub fn set_profile(
        &self,
        user_id: &str,
        profile: &std::collections::HashMap<String, String>,
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM profile WHERE user_id = ?1", params![user_id])
            .map_err(|e| e.to_string())?;
        for (k, v) in profile {
            if v.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO profile (user_id, key, value) VALUES (?1, ?2, ?3)",
                params![user_id, k, v],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    // ---------- AI 技能（Skill）管理 ----------

    /// 当前账号的全部技能（含禁用的）。
    pub fn list_skills(&self, user_id: &str) -> Result<Vec<Skill>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT name, description, prompt, enabled FROM skills
                     WHERE user_id = ?1 ORDER BY name",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![user_id], |row| {
                    Ok(Skill {
                        name: row.get(0)?,
                        description: row.get(1)?,
                        prompt: row.get(2)?,
                        enabled: row.get::<_, i64>(3)? != 0,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())
        })
    }

    /// 当前账号启用的技能（注入智能体提示词用）。
    pub fn enabled_skills(&self, user_id: &str) -> Result<Vec<Skill>, String> {
        Ok(self
            .list_skills(user_id)?
            .into_iter()
            .filter(|s| s.enabled)
            .collect())
    }

    /// 导入技能：解析 Skill 文件 JSON，写 skills 表（同名覆盖），
    /// 附带的知识条目逐条写入 knowledge 表（RAG 检索直接复用）。
    /// 返回技能名，供前端提示「已导入 xxx」。
    pub fn import_skill(&self, user_id: &str, json: &str) -> Result<String, String> {
        let import: SkillImport =
            serde_json::from_str(json).map_err(|e| format!("Skill 文件格式错误: {e}"))?;
        if import.name.trim().is_empty() || import.prompt.trim().is_empty() {
            return Err("Skill 缺少 name 或 prompt 字段".to_string());
        }
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO skills (user_id, name, description, prompt, enabled)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(user_id, name) DO UPDATE SET
                   description = excluded.description,
                   prompt = excluded.prompt,
                   enabled = excluded.enabled",
                params![
                    user_id,
                    import.name,
                    import.description,
                    import.prompt,
                    import.enabled.unwrap_or(true) as i64
                ],
            )
            .map_err(|e| e.to_string())?;
            for k in &import.knowledge {
                conn.execute(
                    "INSERT OR REPLACE INTO knowledge (title, content, keywords)
                     VALUES (?1, ?2, ?3)",
                    params![k.title, k.content, k.keywords],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        })?;
        Ok(import.name)
    }

    /// 启停当前账号的某个技能；技能不存在时报错。
    pub fn set_skill_enabled(
        &self,
        user_id: &str,
        name: &str,
        enabled: bool,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            let n = conn
                .execute(
                    "UPDATE skills SET enabled = ?3 WHERE user_id = ?1 AND name = ?2",
                    params![user_id, name, enabled as i64],
                )
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err(format!("技能不存在: {name}"));
            }
            Ok(())
        })
    }

    /// 删除当前账号技能；已写入的知识条目保留为实例公共语料。
    pub fn delete_skill(&self, user_id: &str, name: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM skills WHERE user_id = ?1 AND name = ?2",
                params![user_id, name],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// 只有附件归属账号可以读取；同时限制在 attachments/ 内，防止目录穿越。
    pub fn read_attachment(&self, user_id: &str, path: &str) -> Result<Vec<u8>, String> {
        let owner = self.with_conn(|conn| {
            conn.query_row(
                "SELECT user_id FROM attachments WHERE path = ?1",
                params![path],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())
        })?;
        if owner.as_deref() != Some(user_id) {
            return Err("附件不存在或无权访问".to_string());
        }
        let p = Path::new(path);
        let att_dir = self.dir.join("attachments");
        let canonical = p.canonicalize().map_err(|e| format!("附件不存在: {e}"))?;
        if !canonical.starts_with(att_dir.canonicalize().unwrap_or_else(|_| att_dir.clone())) {
            return Err("只允许读取 attachments 目录内的附件".to_string());
        }
        std::fs::read(&canonical).map_err(|e| format!("读取附件失败: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{LoginInput, RegisterInput};
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDir(PathBuf);
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_dir(name: &str) -> TestDir {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("db-{name}-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        TestDir(path)
    }

    fn entry(id: &str, title: &str) -> Entry {
        Entry {
            id: id.to_string(),
            category: "project".to_string(),
            title: title.to_string(),
            start_date: "2026-01-01".to_string(),
            end_date: None,
            level: None,
            description: None,
            tags: vec![],
            attachment_path: None,
            extras: serde_json::json!({}),
            created_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    fn register(db: &Db, name: &str, email: &str) -> crate::auth::AuthSession {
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
    fn accounts_have_independent_entries_profiles_attachments_skills_and_config() {
        let dir = test_dir("account-isolation");
        let db = Db::open(&dir.0).unwrap();
        let alice = register(&db, "Alice", "alice@example.com");
        let bob = register(&db, "Bob", "bob@example.com");

        // 同一个 id 在两个账号中可以各自存在，不能互相 REPLACE。
        db.upsert(&alice.user.id, &entry("shared-id", "Alice 的项目"))
            .unwrap();
        db.upsert(&bob.user.id, &entry("shared-id", "Bob 的项目"))
            .unwrap();
        db.upsert(&alice.user.id, &entry("alice-only", "Alice 的私有成果"))
            .unwrap();
        assert_eq!(db.list(&alice.user.id).unwrap().len(), 2);
        assert_eq!(db.list(&bob.user.id).unwrap().len(), 1);
        assert_eq!(
            db.get(&alice.user.id, "shared-id").unwrap().unwrap().title,
            "Alice 的项目"
        );
        assert_eq!(
            db.get(&bob.user.id, "shared-id").unwrap().unwrap().title,
            "Bob 的项目"
        );
        assert!(db.get(&bob.user.id, "alice-only").unwrap().is_none());

        db.set_profile(
            &alice.user.id,
            &HashMap::from([("name".to_string(), "Alice".to_string())]),
        )
        .unwrap();
        db.set_profile(
            &bob.user.id,
            &HashMap::from([("name".to_string(), "Bob".to_string())]),
        )
        .unwrap();
        assert_eq!(
            db.get_profile(&alice.user.id).unwrap().get("name"),
            Some(&"Alice".to_string())
        );
        assert_eq!(
            db.get_profile(&bob.user.id).unwrap().get("name"),
            Some(&"Bob".to_string())
        );

        let alice_file = db
            .save_attachment(&alice.user.id, "proof.txt", b"alice-proof")
            .unwrap();
        let bob_file = db
            .save_attachment(&bob.user.id, "proof.txt", b"bob-proof")
            .unwrap();
        assert_eq!(
            db.read_attachment(&alice.user.id, &alice_file).unwrap(),
            b"alice-proof"
        );
        assert!(db.read_attachment(&bob.user.id, &alice_file).is_err());
        assert!(db.read_attachment(&alice.user.id, &bob_file).is_err());

        db.import_skill(
            &alice.user.id,
            r#"{"name":"writing","prompt":"Alice prompt"}"#,
        )
        .unwrap();
        db.import_skill(&bob.user.id, r#"{"name":"writing","prompt":"Bob prompt"}"#)
            .unwrap();
        assert_eq!(
            db.list_skills(&alice.user.id).unwrap()[0].prompt,
            "Alice prompt"
        );
        assert_eq!(
            db.list_skills(&bob.user.id).unwrap()[0].prompt,
            "Bob prompt"
        );

        crate::config::save(
            &dir.0,
            &alice.user.id,
            r#"{"apiKey":"alice-key","model":"alice-model"}"#,
        )
        .unwrap();
        crate::config::save(
            &dir.0,
            &bob.user.id,
            r#"{"apiKey":"bob-key","model":"bob-model"}"#,
        )
        .unwrap();
        assert_eq!(
            crate::config::load_default(&dir.0, &alice.user.id)
                .unwrap()
                .unwrap()
                .api_key
                .as_deref(),
            Some("alice-key")
        );
        assert_eq!(
            crate::config::load_default(&dir.0, &bob.user.id)
                .unwrap()
                .unwrap()
                .model
                .as_deref(),
            Some("bob-model")
        );

        // 删除 Bob 的同 id 条目不能影响 Alice。
        db.delete(&bob.user.id, "shared-id").unwrap();
        assert!(db.get(&bob.user.id, "shared-id").unwrap().is_none());
        assert!(db.get(&alice.user.id, "shared-id").unwrap().is_some());
        assert!(crate::auth::require_user(&db, "invalid-token").is_err());
        assert!(crate::auth::require_user(&db, &alice.token).is_ok());

        // 已退出会话不能继续读写。
        crate::auth::logout(&db, &bob.token).unwrap();
        assert!(crate::auth::require_user(&db, &bob.token).is_err());
        let bob_again = crate::auth::login(
            &db,
            LoginInput {
                email: "bob@example.com".to_string(),
                password: "password-123".to_string(),
            },
        )
        .unwrap();
        assert_eq!(bob_again.user.id, bob.user.id);
    }

    #[test]
    fn legacy_shared_archive_is_claimed_by_first_registered_account() {
        let dir = test_dir("legacy-first-register");
        let conn = Connection::open(dir.0.join("cvvault.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE entries (
                id TEXT PRIMARY KEY, category TEXT NOT NULL, title TEXT NOT NULL,
                start_date TEXT NOT NULL, end_date TEXT, level TEXT, description TEXT,
                tags_json TEXT NOT NULL DEFAULT '[]', attachment_path TEXT,
                created_at TEXT NOT NULL, extras_json TEXT NOT NULL DEFAULT '{}'
            );
            CREATE TABLE profile (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO entries (id, category, title, start_date, created_at)
            VALUES ('legacy-entry', 'project', '旧成果', '2025-01-01', '2025-01-01T00:00:00Z');
            INSERT INTO profile (key, value) VALUES ('name', '旧用户');",
        )
        .unwrap();
        drop(conn);

        let db = Db::open(&dir.0).unwrap();
        let first = register(&db, "首位用户", "first@example.com");
        let second = register(&db, "第二位用户", "second@example.com");
        assert_eq!(db.list(&first.user.id).unwrap()[0].title, "旧成果");
        assert_eq!(
            db.get_profile(&first.user.id).unwrap().get("name"),
            Some(&"旧用户".to_string())
        );
        assert!(db.list(&second.user.id).unwrap().is_empty());
        assert!(db.get_profile(&second.user.id).unwrap().is_empty());
    }

    #[test]
    fn existing_legacy_archive_belongs_to_earliest_account() {
        let dir = test_dir("legacy-earliest-user");
        let conn = Connection::open(dir.0.join("cvvault.db")).unwrap();
        crate::auth::init(&conn).unwrap();
        conn.execute_batch(
            "CREATE TABLE profile (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO profile (key, value) VALUES ('name', '最早账号');
            INSERT INTO users (id, name, email, password_salt, password_hash, created_at)
            VALUES
              ('later', 'Later', 'later@example.com', 's', 'h', '2026-01-02T00:00:00Z'),
              ('earliest', 'First', 'first@example.com', 's', 'h', '2026-01-01T00:00:00Z');",
        )
        .unwrap();
        drop(conn);
        let db = Db::open(&dir.0).unwrap();
        assert_eq!(
            db.get_profile("earliest").unwrap().get("name"),
            Some(&"最早账号".to_string())
        );
        assert!(db.get_profile("later").unwrap().is_empty());
    }
}
