//! 可迁移备份：成果、个人信息与支撑材料作为一个完整数据单元。
//!
//! v1 备份只有 entries，仍可导入；v2 新增 profile 与 attachments。
//! 附件内容使用 Base64，空字符串代表合法的零字节材料，None 代表待补 / 已缺失。
//! 导入时重新落盘并改写路径，不把原设备的绝对路径当作可移植数据。

use crate::db::{Db, Entry};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

const BACKUP_VERSION: u32 = 2;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Backup {
    app: String,
    version: u32,
    exported_at: String,
    #[serde(default)]
    entries: Vec<Entry>,
    /// 旧备份没有此字段；完整覆盖时 None 会恢复为空个人信息。
    #[serde(default)]
    profile: Option<HashMap<String, String>>,
    /// 缺省即空材料列表，允许只备份成果。
    #[serde(default)]
    attachments: Vec<BackupAttachment>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupAttachment {
    /// 备份内的关联键；仅在导出设备上恰好等于旧附件路径。
    source_path: String,
    file_name: String,
    /// Some("") 是空材料；None 是导出时已缺失、等待后续补充的材料。
    #[serde(default)]
    data_base64: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub entries: usize,
    pub attachments: usize,
    pub missing_attachments: usize,
    pub profile_imported: bool,
}

/// 导出完整备份。缺失文件保留为待补占位，不阻塞其他数据导出。
pub fn export(db: &Db, user_id: &str, exported_at: &str) -> Result<String, String> {
    let entries = db.list(user_id)?;
    let profile = db.get_profile(user_id)?;
    let paths: BTreeSet<String> = entries
        .iter()
        .filter_map(|entry| entry.attachment_path.clone())
        .chain(profile.get("photo").cloned())
        .collect();
    let attachments = paths
        .into_iter()
        .map(|path| {
            let file_name = Path::new(&path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("attachment.bin")
                .to_string();
            BackupAttachment {
                data_base64: db
                    .read_attachment(user_id, &path)
                    .ok()
                    .map(|bytes| BASE64.encode(bytes)),
                source_path: path,
                file_name,
            }
        })
        .collect();
    serde_json::to_string_pretty(&Backup {
        app: "cv-vault".to_string(),
        version: BACKUP_VERSION,
        exported_at: exported_at.to_string(),
        entries,
        profile: Some(profile),
        attachments,
    })
    .map_err(|e| e.to_string())
}

/// 完整覆盖导入：备份是成果、个人信息和附件的唯一来源。
/// 先解析并解码全部内容，确认备份有效后才清除现有档案。
pub fn import(db: &Db, user_id: &str, json: &str) -> Result<ImportSummary, String> {
    let backup: Backup =
        serde_json::from_str(json).map_err(|e| format!("备份文件格式错误: {e}"))?;
    if backup.app != "cv-vault" {
        return Err("这不是履历保险库备份文件".to_string());
    }
    if backup.version == 0 || backup.version > BACKUP_VERSION {
        return Err(format!("暂不支持备份版本 {}", backup.version));
    }

    // 先完成所有 Base64 校验，避免格式错误破坏当前档案。
    let mut decoded = Vec::new();
    for material in backup.attachments {
        let bytes = material
            .data_base64
            .map(|encoded| {
                BASE64
                    .decode(encoded)
                    .map_err(|e| format!("材料 {} 解码失败: {e}", material.file_name))
            })
            .transpose()?;
        decoded.push((material.source_path, material.file_name, bytes));
    }

    // 附件也完整替换，避免旧文件在新机器上被误认为备份内容。
    db.clear_attachments(user_id)?;
    let mut restored: HashMap<String, Option<String>> = HashMap::new();
    let mut attachment_count = 0;
    for (source_path, file_name, bytes) in decoded {
        match bytes {
            Some(bytes) => {
                let path = db.save_attachment(user_id, &file_name, &bytes)?;
                restored.insert(source_path, Some(path));
                attachment_count += 1;
            }
            None => {
                restored.insert(source_path, None);
            }
        }
    }

    let mut missing_count = 0;
    let resolve_path = |old: &str, missing: &mut usize| match restored.get(old) {
        Some(Some(path)) => Some(path.clone()),
        Some(None) | None => {
            *missing += 1;
            None
        }
    };

    let entry_count = backup.entries.len();
    let mut entries = backup.entries;
    for entry in &mut entries {
        if let Some(old) = entry.attachment_path.take() {
            entry.attachment_path = resolve_path(&old, &mut missing_count);
        }
    }

    // v1 没有个人信息字段，完整覆盖时同样清空旧个人信息。
    let profile_imported = backup.profile.is_some();
    let mut profile = backup.profile.unwrap_or_default();
    if let Some(old) = profile.get("photo").cloned() {
        match resolve_path(&old, &mut missing_count) {
            Some(path) => {
                profile.insert("photo".to_string(), path);
            }
            None => {
                profile.remove("photo");
            }
        }
    }
    db.replace_archive(user_id, &entries, &profile)?;

    Ok(ImportSummary {
        entries: entry_count,
        attachments: attachment_count,
        missing_attachments: missing_count,
        profile_imported,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    const USER: &str = "test-user";

    struct TestDir(std::path::PathBuf);
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_dir(name: &str) -> TestDir {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("backup-{name}-{unique}"));
        std::fs::create_dir_all(&path).unwrap();
        TestDir(path)
    }

    fn entry(id: &str, attachment_path: Option<String>) -> Entry {
        Entry {
            id: id.to_string(),
            category: "certificate".to_string(),
            title: id.to_string(),
            start_date: "2026-12-06".to_string(),
            end_date: None,
            level: None,
            description: None,
            tags: vec![],
            attachment_path,
            extras: serde_json::json!({}),
            created_at: "2026-12-06T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn round_trip_replaces_existing_archive_and_accepts_empty_material() {
        let source = test_dir("source");
        let target = test_dir("target");
        let source_db = Db::open(&source.0).unwrap();
        let target_db = Db::open(&target.0).unwrap();

        // 目标账号故意放入旧成果、旧个人信息和旧附件，导入后都必须消失。
        let stale_file = target_db
            .save_attachment(USER, "旧材料.pdf", b"stale")
            .unwrap();
        target_db
            .upsert(USER, &entry("stale-entry", Some(stale_file.clone())))
            .unwrap();
        target_db
            .set_profile(
                USER,
                &HashMap::from([("name".to_string(), "旧姓名".to_string())]),
            )
            .unwrap();

        let file = source_db
            .save_attachment(USER, "证明.pdf", b"proof")
            .unwrap();
        let empty = source_db.save_attachment(USER, "待补.txt", b"").unwrap();
        source_db
            .upsert(USER, &entry("with-file", Some(file.clone())))
            .unwrap();
        source_db
            .upsert(USER, &entry("empty-file", Some(empty.clone())))
            .unwrap();
        source_db.upsert(USER, &entry("no-file", None)).unwrap();
        source_db
            .set_profile(USER, &HashMap::from([("photo".to_string(), file.clone())]))
            .unwrap();

        let json = export(&source_db, USER, "2026-12-06T00:00:00Z").unwrap();
        let summary = import(&target_db, USER, &json).unwrap();
        assert_eq!(summary.entries, 3);
        assert_eq!(summary.attachments, 2);
        assert_eq!(summary.missing_attachments, 0);
        assert!(summary.profile_imported);
        assert_eq!(target_db.list(USER).unwrap().len(), 3);
        assert!(target_db.get(USER, "stale-entry").unwrap().is_none());
        assert!(!Path::new(&stale_file).exists());

        let restored = target_db.get(USER, "with-file").unwrap().unwrap();
        let restored_path = restored.attachment_path.unwrap();
        assert_ne!(restored_path, file);
        assert_eq!(
            target_db.read_attachment(USER, &restored_path).unwrap(),
            b"proof"
        );
        let empty_path = target_db
            .get(USER, "empty-file")
            .unwrap()
            .unwrap()
            .attachment_path
            .unwrap();
        assert!(target_db
            .read_attachment(USER, &empty_path)
            .unwrap()
            .is_empty());
        assert!(target_db
            .get(USER, "no-file")
            .unwrap()
            .unwrap()
            .attachment_path
            .is_none());
        let profile = target_db.get_profile(USER).unwrap();
        assert_eq!(profile.get("photo"), Some(&restored_path));
        assert!(!profile.contains_key("name"));
    }

    #[test]
    fn imports_legacy_backup_as_complete_replacement() {
        let target = test_dir("legacy");
        let db = Db::open(&target.0).unwrap();
        db.upsert(USER, &entry("stale-entry", None)).unwrap();
        db.set_profile(
            USER,
            &HashMap::from([("name".to_string(), "旧姓名".to_string())]),
        )
        .unwrap();
        let json = serde_json::json!({
            "app": "cv-vault",
            "version": 1,
            "exportedAt": "2026-12-06T00:00:00Z",
            "entries": [entry("legacy-entry", None)]
        })
        .to_string();
        let summary = import(&db, USER, &json).unwrap();
        assert_eq!(summary.entries, 1);
        assert_eq!(summary.attachments, 0);
        assert!(!summary.profile_imported);
        assert!(db.get(USER, "stale-entry").unwrap().is_none());
        assert!(db.get_profile(USER).unwrap().is_empty());
    }

    #[test]
    fn import_replaces_only_the_authenticated_account() {
        let dir = test_dir("account-scoped-import");
        let db = Db::open(&dir.0).unwrap();
        let alice_file = db.save_attachment(USER, "alice.txt", b"alice").unwrap();
        let bob_file = db.save_attachment("bob", "bob.txt", b"bob").unwrap();
        db.upsert(USER, &entry("alice", Some(alice_file.clone())))
            .unwrap();
        db.upsert("bob", &entry("bob-old", Some(bob_file.clone())))
            .unwrap();
        db.set_profile(
            USER,
            &HashMap::from([("name".to_string(), "Alice".to_string())]),
        )
        .unwrap();
        db.set_profile(
            "bob",
            &HashMap::from([("name".to_string(), "Bob".to_string())]),
        )
        .unwrap();

        let json = export(&db, USER, "2026-12-06T00:00:00Z").unwrap();
        import(&db, "bob", &json).unwrap();

        assert!(db.get(USER, "alice").unwrap().is_some());
        assert!(db.get("bob", "bob-old").unwrap().is_none());
        assert!(db.get("bob", "alice").unwrap().is_some());
        assert_eq!(db.read_attachment(USER, &alice_file).unwrap(), b"alice");
        assert!(!Path::new(&bob_file).exists());
        assert_eq!(
            db.get_profile(USER).unwrap().get("name"),
            Some(&"Alice".to_string())
        );
        assert_eq!(
            db.get_profile("bob").unwrap().get("name"),
            Some(&"Alice".to_string())
        );
    }

    #[test]
    fn invalid_material_does_not_clear_current_archive() {
        let target = test_dir("invalid");
        let db = Db::open(&target.0).unwrap();
        let file = db.save_attachment(USER, "现有.pdf", b"current").unwrap();
        db.upsert(USER, &entry("current-entry", Some(file.clone())))
            .unwrap();
        db.set_profile(
            USER,
            &HashMap::from([("name".to_string(), "当前用户".to_string())]),
        )
        .unwrap();
        let json = serde_json::json!({
            "app": "cv-vault",
            "version": 2,
            "exportedAt": "2026-12-06T00:00:00Z",
            "entries": [],
            "attachments": [{
                "sourcePath": "bad.pdf",
                "fileName": "bad.pdf",
                "dataBase64": "%%%not-base64%%%"
            }]
        })
        .to_string();
        assert!(import(&db, USER, &json).is_err());
        assert!(db.get(USER, "current-entry").unwrap().is_some());
        assert_eq!(db.read_attachment(USER, &file).unwrap(), b"current");
        assert_eq!(
            db.get_profile(USER).unwrap().get("name").unwrap(),
            "当前用户"
        );
    }
}
