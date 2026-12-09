//! 申请材料通道：AI 匹配材料并写申请书，Rust 生成真实 ZIP。
//! 前端只提交接口配置与通知；档案、个人信息和附件统一从后端读取。

use super::client::chat_once;
use super::prompts::materials::build_materials_prompt;
use super::{AIConfig, ChatMessage};
use crate::db::Db;
#[cfg(test)]
use crate::db::Entry;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaterialPlan {
    application: String,
    materials: Vec<MaterialRequirement>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaterialRequirement {
    name: String,
    #[serde(default)]
    entry_id: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

/// 一项材料的最终状态由后端根据真实附件决定，不信任模型自报的“已具备”。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MaterialItem {
    pub name: String,
    pub entry_id: Option<String>,
    pub status: String,
    pub file_name: Option<String>,
    pub note: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialsResult {
    pub application: String,
    pub materials: Vec<MaterialItem>,
    pub missing: Vec<String>,
    pub package_name: String,
    /// ZIP 字节沿用现有附件接口的 JSON 数组传输方式，前端直接转 Blob 下载。
    pub package_data: Vec<u8>,
}

/// 一次完成申请书、材料清单和支撑材料 ZIP。
pub async fn generate(
    db: &Db,
    user_id: &str,
    config: &AIConfig,
    notice_text: &str,
) -> Result<MaterialsResult, String> {
    if notice_text.trim().is_empty() {
        return Err("请先粘贴通知原文，或写下你的需求".to_string());
    }
    let entries = db.list(user_id)?;
    let profile = db.get_profile(user_id)?;
    let system = build_materials_prompt(&entries, &profile, notice_text);
    let history = vec![ChatMessage {
        role: "user".to_string(),
        content: Some("请整理支撑材料、起草申请书，并由系统打包现有证明。".to_string()),
        tool_calls: None,
        tool_call_id: None,
    }];
    let reply = chat_once(config, &system, &history, &[]).await?;
    let text = reply.content.unwrap_or_default();
    let plan = parse_plan(&text)?;
    package(db, user_id, plan)
}

fn parse_plan(text: &str) -> Result<MaterialPlan, String> {
    let cleaned = text
        .trim()
        .strip_prefix("```json")
        .or_else(|| text.trim().strip_prefix("```"))
        .unwrap_or(text.trim())
        .trim_end_matches("```")
        .trim();
    let start = cleaned.find('{').ok_or("AI 没有返回材料 JSON，请重试")?;
    let end = cleaned
        .rfind('}')
        .ok_or("AI 返回的材料 JSON 不完整，请重试")?;
    let plan: MaterialPlan = serde_json::from_str(&cleaned[start..=end])
        .map_err(|e| format!("AI 材料格式无法解析，请重试：{e}"))?;
    if plan.application.trim().is_empty() || plan.materials.is_empty() {
        return Err("AI 返回的申请书或材料清单为空，请重试".to_string());
    }
    Ok(plan)
}

/// 读取真实附件、列出缺项并打包。该函数不依赖 AI，便于独立测试。
fn package(db: &Db, user_id: &str, plan: MaterialPlan) -> Result<MaterialsResult, String> {
    let mut items = Vec::new();
    let mut missing = Vec::new();
    let mut files = Vec::new();

    for requirement in plan.materials {
        let name = requirement.name.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let note = requirement.note.unwrap_or_default().trim().to_string();
        let entry = requirement
            .entry_id
            .as_deref()
            .and_then(|id| db.get(user_id, id).ok().flatten());
        let mut status = "missing".to_string();
        let mut file_name = None;

        if let Some(entry) = entry {
            if let Some(path) = entry.attachment_path.as_deref() {
                if let Ok(bytes) = db.read_attachment(user_id, path) {
                    let original = safe_file_name(path);
                    let archive_name = format!("{:02}-{original}", files.len() + 1);
                    files.push((archive_name.clone(), bytes));
                    status = "ready".to_string();
                    file_name = Some(archive_name);
                }
            }
        }
        if status == "missing" {
            missing.push(format_missing(&name, &note));
        }
        items.push(MaterialItem {
            name,
            entry_id: requirement.entry_id,
            status,
            file_name,
            note,
        });
    }

    if items.is_empty() {
        return Err("材料清单为空，请重新生成".to_string());
    }
    let application = plan.application.trim().to_string();
    let missing_markdown = if missing.is_empty() {
        "# 缺少材料清单\n\n无，通知与档案中识别到的材料均已附上。\n".to_string()
    } else {
        format!("# 缺少材料清单\n\n{}\n", missing.join("\n\n"))
    };
    let package_data = write_zip(&application, &missing_markdown, &files)?;
    Ok(MaterialsResult {
        application,
        materials: items,
        missing,
        package_name: "申请材料包.zip".to_string(),
        package_data,
    })
}

fn format_missing(name: &str, note: &str) -> String {
    if note.is_empty() {
        format!("- [ ] {name}")
    } else {
        format!("- [ ] {name}：{note}")
    }
}

fn safe_file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("材料.bin")
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

fn write_zip(
    application: &str,
    missing_markdown: &str,
    files: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, String> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in files {
        zip.start_file(format!("支撑材料/{name}"), options)
            .map_err(|e| format!("创建材料包失败：{e}"))?;
        zip.write_all(bytes)
            .map_err(|e| format!("写入材料包失败：{e}"))?;
    }
    zip.start_file("申请书.md", options)
        .and_then(|_| {
            zip.write_all(application.as_bytes())
                .map_err(zip::result::ZipError::Io)
        })
        .map_err(|e| format!("写入申请书失败：{e}"))?;
    zip.start_file("缺少材料清单.md", options)
        .and_then(|_| {
            zip.write_all(missing_markdown.as_bytes())
                .map_err(zip::result::ZipError::Io)
        })
        .map_err(|e| format!("写入缺项清单失败：{e}"))?;
    Ok(zip
        .finish()
        .map_err(|e| format!("完成材料包失败：{e}"))?
        .into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn package_contains_real_files_and_missing_list() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "materials-test-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let db = Db::open(&dir).unwrap();
        let path = db
            .save_attachment("test-user", "成绩单.pdf", b"transcript")
            .unwrap();
        let entry = Entry {
            id: "course-1".to_string(),
            category: "course".to_string(),
            title: "本科成绩单".to_string(),
            start_date: "2026-06-30".to_string(),
            end_date: None,
            level: None,
            description: None,
            tags: vec![],
            attachment_path: Some(path),
            extras: serde_json::json!({}),
            created_at: "2026-06-30T00:00:00Z".to_string(),
        };
        db.upsert("test-user", &entry).unwrap();
        let result = package(
            &db,
            "test-user",
            MaterialPlan {
                application: "# 申请书\n\n正文".to_string(),
                materials: vec![
                    MaterialRequirement {
                        name: "本科成绩单".to_string(),
                        entry_id: Some("course-1".to_string()),
                        note: Some("加权平均分 89.2".to_string()),
                    },
                    MaterialRequirement {
                        name: "身份证明".to_string(),
                        entry_id: None,
                        note: Some("需补充身份证复印件".to_string()),
                    },
                ],
            },
        )
        .unwrap();
        assert_eq!(result.materials[0].status, "ready");
        assert_eq!(result.materials[1].status, "missing");
        assert_eq!(result.missing.len(), 1);

        let archived_name = format!(
            "支撑材料/{}",
            result.materials[0].file_name.as_deref().unwrap()
        );
        let reader = Cursor::new(result.package_data);
        let mut archive = zip::ZipArchive::new(reader).unwrap();
        let mut transcript = String::new();
        use std::io::Read;
        archive
            .by_name(&archived_name)
            .unwrap()
            .read_to_string(&mut transcript)
            .unwrap();
        assert_eq!(transcript, "transcript");
        assert!(archive.by_name("申请书.md").is_ok());
        assert!(archive.by_name("缺少材料清单.md").is_ok());
        drop(archive);
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
