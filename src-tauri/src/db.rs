//! SQLite 数据层：成果条目的建表、增删改查、备份导入导出。
//!
//! 设计原则：所有 SQL 和序列化细节收敛在本模块，
//! lib.rs 只做 Tauri 装配，保持分层清晰。

use rusqlite::{params, Connection, Row};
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

/// 建表语句：幂等。旧库中的 expires_at 列不再读取或写入。
const CREATE_TABLE: &str = "
CREATE TABLE IF NOT EXISTS entries (
    id              TEXT PRIMARY KEY,
    category        TEXT NOT NULL,
    title           TEXT NOT NULL,
    start_date      TEXT NOT NULL,
    end_date        TEXT,
    level           TEXT,
    description     TEXT,
    tags_json       TEXT NOT NULL DEFAULT '[]',
    attachment_path TEXT,
    created_at      TEXT NOT NULL,
    extras_json     TEXT NOT NULL DEFAULT '{}'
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
fn entry_params(entry: &Entry) -> Result<Vec<Box<dyn rusqlite::ToSql>>, String> {
    let tags_json = serde_json::to_string(&entry.tags).map_err(|e| e.to_string())?;
    let extras_json = serde_json::to_string(&entry.extras).map_err(|e| e.to_string())?;
    Ok(vec![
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

/// 个人信息档案：键值表，单用户单份，字段可随版本扩展
const CREATE_PROFILE_TABLE: &str = "
CREATE TABLE IF NOT EXISTS profile (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);";

/// AI 技能表：导入的 Skill（提示词片段 + 启停开关）。
/// Skill 是用户可导入的能力扩展包，含 name / description / prompt 文本。
const CREATE_SKILLS_TABLE: &str = "
CREATE TABLE IF NOT EXISTS skills (
    name        TEXT PRIMARY KEY,
    description TEXT NOT NULL DEFAULT '',
    prompt      TEXT NOT NULL,
    enabled     INTEGER NOT NULL DEFAULT 1
);";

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

impl Db {
    /// 在给定目录打开（不存在则创建）SQLite 数据库，并确保表结构就绪
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("无法创建数据目录: {e}"))?;
        let conn =
            Connection::open(dir.join("cvvault.db")).map_err(|e| format!("无法打开数据库: {e}"))?;
        conn.execute(CREATE_TABLE, [])
            .map_err(|e| format!("初始化表结构失败: {e}"))?;
        // 老库升级：entries 表补 extras_json 弹性列（重复列错误说明已存在，忽略）
        if let Err(e) = conn.execute(
            "ALTER TABLE entries ADD COLUMN extras_json TEXT NOT NULL DEFAULT '{}'",
            [],
        ) {
            if !e.to_string().contains("duplicate column") {
                return Err(format!("迁移 extras_json 列失败: {e}"));
            }
        }
        conn.execute(CREATE_KNOWLEDGE_TABLE, [])
            .map_err(|e| format!("初始化知识表失败: {e}"))?;
        conn.execute(CREATE_PROFILE_TABLE, [])
            .map_err(|e| format!("初始化个人信息表失败: {e}"))?;
        conn.execute(CREATE_SKILLS_TABLE, [])
            .map_err(|e| format!("初始化技能表失败: {e}"))?;
        crate::auth::init(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            dir: dir.to_path_buf(),
        })
    }

    /// 数据目录路径（配置文件 ai.config.json 与附件共用此目录）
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

    /// 全量条目，按开始时间倒序（时间线视图）
    pub fn list(&self) -> Result<Vec<Entry>, String> {
        self.with_conn(|conn| {
            let sql = format!("SELECT {COLUMNS} FROM entries ORDER BY start_date DESC");
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], entry_from_row)
                .map_err(|e| e.to_string())?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())
        })
    }

    /// 写入或覆盖一条成果（id 相同则覆盖，导入与编辑共用）
    pub fn upsert(&self, entry: &Entry) -> Result<(), String> {
        self.with_conn(|conn| {
            let sql = format!(
                "INSERT OR REPLACE INTO entries ({COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
            );
            let params_vec = entry_params(entry)?;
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
        entries: &[Entry],
        profile: &std::collections::HashMap<String, String>,
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "数据库锁不可用".to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM entries", [])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM profile", [])
            .map_err(|e| e.to_string())?;
        let sql = format!(
            "INSERT INTO entries ({COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
        );
        for entry in entries {
            let params_vec = entry_params(entry)?;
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
                "INSERT INTO profile (key, value) VALUES (?1, ?2)",
                params![key, value],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// 按 id 删除
    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM entries WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// 按 id 查询单条（AI 的 update_entry 工具需要先读后改）
    pub fn get(&self, id: &str) -> Result<Option<Entry>, String> {
        self.with_conn(|conn| {
            let sql = format!("SELECT {COLUMNS} FROM entries WHERE id = ?1");
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let mut rows = stmt
                .query_map(params![id], entry_from_row)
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

    /// 清空全部附件目录；仅在备份通过完整解析与解码后由覆盖导入调用。
    pub fn clear_attachments(&self) -> Result<(), String> {
        let att_dir = self.dir.join("attachments");
        if att_dir.exists() {
            std::fs::remove_dir_all(&att_dir).map_err(|e| format!("清除旧附件失败: {e}"))?;
        }
        std::fs::create_dir_all(&att_dir).map_err(|e| format!("重建附件目录失败: {e}"))
    }

    /// 保存证明材料到数据目录的 attachments/ 子目录，返回绝对路径。
    /// 文件名做非法字符清洗并加时间戳前缀，避免同名覆盖。
    /// 桌面命令与 HTTP 服务端共用此方法，保证两端行为一致。
    pub fn save_attachment(&self, file_name: &str, data: &[u8]) -> Result<String, String> {
        let att_dir = self.dir.join("attachments");
        std::fs::create_dir_all(&att_dir).map_err(|e| e.to_string())?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let safe = file_name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
        let path = att_dir.join(format!("{ts}-{safe}"));
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().to_string())
    }

    /// 读取个人信息档案（键值表 → 映射；空库返回空映射）
    pub fn get_profile(&self) -> Result<std::collections::HashMap<String, String>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT key, value FROM profile")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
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

    /// 写入个人信息档案：整体覆盖（先清空再逐键写入，删除被清空的字段）
    pub fn set_profile(
        &self,
        profile: &std::collections::HashMap<String, String>,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM profile", [])
                .map_err(|e| e.to_string())?;
            for (k, v) in profile {
                if v.trim().is_empty() {
                    continue; // 空字段不落库，保持档案干净
                }
                conn.execute(
                    "INSERT OR REPLACE INTO profile (key, value) VALUES (?1, ?2)",
                    params![k, v],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    }

    // ---------- AI 技能（Skill）管理 ----------

    /// 全部技能（含禁用的，前端管理界面需要完整列表）
    pub fn list_skills(&self) -> Result<Vec<Skill>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT name, description, prompt, enabled FROM skills ORDER BY name")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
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

    /// 仅启用的技能（注入智能体提示词用）
    pub fn enabled_skills(&self) -> Result<Vec<Skill>, String> {
        Ok(self
            .list_skills()?
            .into_iter()
            .filter(|s| s.enabled)
            .collect())
    }

    /// 导入技能：解析 Skill 文件 JSON，写 skills 表（同名覆盖），
    /// 附带的知识条目逐条写入 knowledge 表（RAG 检索直接复用）。
    /// 返回技能名，供前端提示「已导入 xxx」。
    pub fn import_skill(&self, json: &str) -> Result<String, String> {
        let import: SkillImport =
            serde_json::from_str(json).map_err(|e| format!("Skill 文件格式错误: {e}"))?;
        if import.name.trim().is_empty() || import.prompt.trim().is_empty() {
            return Err("Skill 缺少 name 或 prompt 字段".to_string());
        }
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO skills (name, description, prompt, enabled)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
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

    /// 启停某个技能；技能不存在时报错
    pub fn set_skill_enabled(&self, name: &str, enabled: bool) -> Result<(), String> {
        self.with_conn(|conn| {
            let n = conn
                .execute(
                    "UPDATE skills SET enabled = ?2 WHERE name = ?1",
                    params![name, enabled as i64],
                )
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err(format!("技能不存在: {name}"));
            }
            Ok(())
        })
    }

    /// 删除技能（只删 skills 表记录；已写入的知识条目保留，属于公共语料）
    pub fn delete_skill(&self, name: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM skills WHERE name = ?1", params![name])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// 读取附件文件字节（简历渲染照片 / 前端预览证明材料用）。
    /// 路径只接受数据目录 attachments/ 下的文件，防止目录穿越读取任意文件。
    pub fn read_attachment(&self, path: &str) -> Result<Vec<u8>, String> {
        let p = Path::new(path);
        let att_dir = self.dir.join("attachments");
        let canonical = p.canonicalize().map_err(|e| format!("附件不存在: {e}"))?;
        if !canonical.starts_with(att_dir.canonicalize().unwrap_or_else(|_| att_dir.clone())) {
            return Err("只允许读取 attachments 目录内的附件".to_string());
        }
        std::fs::read(&canonical).map_err(|e| format!("读取附件失败: {e}"))
    }
}
