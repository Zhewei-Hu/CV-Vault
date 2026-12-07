//! AI 接口配置的独立加载模块（与智能体工具代码完全分离）。
//!
//! API Key 等敏感配置不再散落在前端 localStorage 里，而是集中到一个
//! 专用配置文件 `ai.config.json`（JSON 格式），由本模块负责读取。
//!
//! 配置文件搜索顺序（先到先用）：
//! 1. 环境变量 `CVVAULT_AI_CONFIG` 指定的完整路径；
//! 2. 数据目录下的 `ai.config.json`（桌面端为系统应用数据目录，
//!    服务端为 `./data` 或 `CVVAULT_DATA_DIR` 目录）。
//!
//! 配置文件里出现的字段会覆盖前端界面配置——即「文件优先」：
//! 团队/个人统一由文件管理 key，界面里只调模型、联网搜索等非敏感项。

use serde::{Deserialize, Serialize};
use std::path::Path;

/// 配置文件内容；所有字段可选，缺什么就用界面配置补什么
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AIConfigFile {
    /// 模型服务 API Key（如智谱 GLM），只从这里或环境变量读取
    pub api_key: Option<String>,
    /// OpenAI 兼容接口地址
    pub base_url: Option<String>,
    /// 模型名（如 glm-4-flash）
    pub model: Option<String>,
    /// 可选采样温度；None 时请求不发送 temperature
    pub temperature: Option<f32>,
    /// 是否启用服务端联网搜索
    pub enable_web_search: Option<bool>,
}

/// 从指定路径加载配置文件；文件不存在返回 None（正常降级），
/// 解析失败返回错误文案（让用户能定位问题）
pub fn load(path: &Path) -> Result<Option<AIConfigFile>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取配置文件失败：{e}"))?;
    let config: AIConfigFile =
        serde_json::from_str(&text).map_err(|e| format!("配置文件格式错误：{e}"))?;
    Ok(Some(config))
}

/// 按搜索顺序定位配置文件并加载。
/// data_dir 为数据目录（桌面端应用数据目录 / 服务端 ./data）。
/// 两个来源都不存在时返回 None。
pub fn load_default(data_dir: &Path) -> Result<Option<AIConfigFile>, String> {
    if let Ok(env_path) = std::env::var("CVVAULT_AI_CONFIG") {
        let p = Path::new(&env_path);
        if p.is_file() {
            return load(p);
        }
    }
    load(&data_dir.join("ai.config.json"))
}

/// 保存设置页提交的 AI 配置；JSON 只作为内部传输格式。
/// 完整校验通过后才写文件，无效输入不会破坏已有密钥。
pub fn save(data_dir: &Path, json: &str) -> Result<AIConfigFile, String> {
    let path = std::env::var("CVVAULT_AI_CONFIG")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| data_dir.join("ai.config.json"));
    save_to(&path, json)
}

fn save_to(path: &Path, json: &str) -> Result<AIConfigFile, String> {
    let mut config: AIConfigFile =
        serde_json::from_str(json).map_err(|e| format!("配置文件不是有效 JSON：{e}"))?;
    config.api_key = clean(config.api_key);
    config.base_url = clean(config.base_url);
    config.model = clean(config.model);

    if config.api_key.is_none() {
        return Err("配置文件缺少有效的 apiKey".into());
    }
    if let Some(url) = &config.base_url {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("baseUrl 必须是 http:// 或 https:// 地址".into());
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
    }
    let output = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    std::fs::write(path, output).map_err(|e| format!("保存 AI 配置失败：{e}"))?;
    Ok(config)
}

fn clean(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("config-{name}-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn imports_and_loads_ui_config() {
        let dir = test_dir("round-trip");
        let path = dir.join("ai.config.json");
        let imported = save_to(
            &path,
            r#"{"baseUrl":"https://api.ppio.com/openai/v1","apiKey":" test-key ","model":"demo-model","temperature":1.0,"enableWebSearch":false}"#,
        )
        .unwrap();
        assert_eq!(imported.api_key.as_deref(), Some("test-key"));
        let loaded = load(&path).unwrap().unwrap();
        assert_eq!(loaded.api_key.as_deref(), Some("test-key"));
        assert_eq!(loaded.model.as_deref(), Some("demo-model"));
        assert_eq!(loaded.temperature, Some(1.0));
        assert_eq!(loaded.enable_web_search, Some(false));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_temperature_remains_optional() {
        let config: AIConfigFile = serde_json::from_str(
            r#"{"baseUrl":"https://api.ppio.com/openai/v1","apiKey":"test-key","model":"demo-model"}"#,
        )
        .unwrap();
        assert_eq!(config.temperature, None);
    }

    #[test]
    fn invalid_import_preserves_existing_config() {
        let dir = test_dir("invalid");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ai.config.json");
        std::fs::write(&path, r#"{"apiKey":"existing-key"}"#).unwrap();
        assert!(save_to(&path, "not-json").is_err());
        assert!(save_to(&path, r#"{"model":"missing-key"}"#).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"apiKey":"existing-key"}"#
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
