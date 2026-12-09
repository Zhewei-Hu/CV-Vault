//! AI 简历生成通道：模型学习模板设计语言后，直接输出完整简历 HTML。
//!
//! 与润色通道一样是一次性请求（无工具循环）；
//! 产物是完整 HTML 文档，前端 v-html 预览、原样下载（打印成 PDF）。
//! 证件照以 __PHOTO__ 占位符形式存在，由前端替换成真实 data URI
//! （照片体积大，不进提示词）。

use super::client::{chat_once, chat_once_with_images};
use super::prompts::resume::{
    build_reference_resume_prompt, build_resume_prompt, language_instruction,
};
use super::{AIConfig, ChatMessage};
use crate::db::Entry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 生成结果：完整简历 HTML（前端把 __PHOTO__ 替换为照片 data URI）
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedResume {
    pub html: String,
}

/// 前端语言选项；旧客户端未传 language 时默认中文。
#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResumeLanguage {
    #[default]
    Zh,
    En,
}

/// 执行一次简历生成：内置 XML 走文本通道，用户参考文件走视觉通道。
/// instructions 为用户的附加需求 / 修改意见（如「突出竞赛」「改成两栏」）。
pub async fn generate(
    config: &AIConfig,
    entries: &[Entry],
    profile: &HashMap<String, String>,
    template_xml: &str,
    has_photo: bool,
    language: ResumeLanguage,
    instructions: Option<&str>,
    reference_images: &[String],
    reference_text: Option<&str>,
    reference_layout: Option<&str>,
    base_html: Option<&str>,
) -> Result<GeneratedResume, String> {
    if entries.is_empty() {
        return Err("请先在生成器右侧勾选要放进简历的成果条目".to_string());
    }
    let reference_mode = !reference_images.is_empty();
    let mut system = if reference_mode {
        build_reference_resume_prompt(
            entries,
            profile,
            has_photo,
            reference_text,
            reference_layout,
            base_html,
        )
    } else {
        build_resume_prompt(entries, profile, template_xml, has_photo)
    };
    if let Some(text) = instructions {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            system.push_str(&format!(
                "\n\n===== 用户的附加需求 / 修改意见（优先满足，不违背上述硬性要求）=====\n{trimmed}"
            ));
        }
    }
    system.push_str(language_instruction(matches!(language, ResumeLanguage::En)));
    let user_prompt =
        "请根据以上信息生成简历 HTML。参考文件只用于设计，不能复制其中的示例人物和经历。";
    let reply = if reference_mode {
        let mut reference_config = config.clone();
        // 温度遵循服务商与用户需求；Kimi 等模型会限制可选值，不能强制为 0。
        // 一致性由固定版式缓存和内容指纹保证，而不是依赖特定模型的温度参数。
        reference_config.enable_web_search = false;
        chat_once_with_images(&reference_config, &system, user_prompt, reference_images)
            .await
            .map_err(|e| {
                format!(
                    "{e}\n上传参考模板需要当前模型支持图片理解（视觉输入），请检查模型能力后重试。"
                )
            })?
    } else {
        let history = vec![ChatMessage {
            role: "user".to_string(),
            content: Some("请根据以上信息生成简历 HTML。".to_string()),
            tool_calls: None,
            tool_call_id: None,
        }];
        chat_once(config, &system, &history, &[]).await?
    };
    let text = reply.content.unwrap_or_default();
    let html = extract_html(&text);
    if html.is_empty() {
        return Err("AI 没有返回可用的 HTML，请重试".to_string());
    }
    Ok(GeneratedResume { html })
}

/// 从模型回复中提取 HTML：剥掉 ```html 围栏，截取第一个标签到最后一个标签。
/// 模型偶发输出解释文字，这里做健壮性兜底。
fn extract_html(text: &str) -> String {
    // 去 markdown 围栏
    let cleaned = text.replace("```html", "").replace("```", "");
    let cleaned = cleaned.trim();
    // 找第一个 HTML 起点：文档声明 / html 标签 / div 标签
    let starts = ["<!DOCTYPE", "<!doctype", "<html", "<div", "<style"];
    let mut start: Option<usize> = None;
    for token in starts {
        if let Some(i) = cleaned.find(token) {
            start = Some(match start {
                Some(prev) => prev.min(i),
                None => i,
            });
        }
    }
    let start = match start {
        Some(i) => i,
        None => return String::new(),
    };
    // 截到最后一个 >，丢掉尾随解释
    let tail = cleaned[start..].trim_end();
    match tail.rfind('>') {
        Some(end) if end > 0 => tail[..=end].to_string(),
        _ => String::new(),
    }
}
