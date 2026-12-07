//! AI 简历生成提示词：让模型「学习模板的设计语言，直接写出简历 HTML」。
//!
//! 与润色通道（polish.rs）同属一次性请求，但产物是完整文档：
//! 模板不再被程序解析渲染，而是作为设计范例注入提示词，
//! 由模型生成带内联样式的完整 HTML——排版自由度远高于固定渲染器。

use crate::db::Entry;
use std::collections::HashMap;

/// 输出契约：AI 生成简历的硬性规则。
/// 核心是「只输出 HTML」与「数据不编造」，其余设计自由度交给模型。
const RESUME_CONTRACT: &str = r#"你是资深简历设计师兼前端工程师。任务：根据用户档案与
成果条目，输出一份完整、精美的中文简历 HTML 文档。

硬性要求：
1. 只输出 HTML 代码本身，不要任何解释文字、不要用 markdown 代码块包裹。
2. 单文件自包含：CSS 写在 <style> 标签内，中文字体栈（"Microsoft YaHei","PingFang SC"）。
3. A4 打印友好：正文 max-width 760px 居中，白底，页边距合理，适合浏览器直接打印成 PDF。
4. 头部个人信息区：姓名大字 + 学校 / 专业 / 学历 / 年级一行 + 联系方式一行
   （电话 / 邮箱 / 现居地 / 政治面貌，缺失的省略）；
   若声明了需要照片，在头部右侧放 <img src="__PHOTO__"/> 作为证件照位
   （约 90px 宽、主题色细边框），否则不要出现图片标签。
5. 章节顺序与标题严格按给定模板的 <section> 列表；条目按时间倒序；
   没有内容的章节整章省略；「个人简介」(bio) 若有内容放在最前。
6. 每条目展示：标题加粗 + 右侧对齐日期 + 级别徽章 + 一句话描述；
   数据必须全部来自给定的 JSON，严禁编造或夸大数字。
7. 用模板 <style primary> 的主题色做视觉点缀：姓名、章节标题装饰
   （左侧竖条或下划线）、级别徽章、链接色等，整体克制专业。
8. 设计要比「普通模板」更讲究：适当的留白、字重对比（标题 600 / 正文 400）、
   行间节奏（条目间距 8~12px）、章节间分割线或留白分区。"#;

/// 组装简历生成的系统提示词 = 契约 + 模板范例 + 个人信息 + 成果条目 JSON
pub fn build_resume_prompt(
    entries: &[Entry],
    profile: &HashMap<String, String>,
    template_xml: &str,
    has_photo: bool,
) -> String {
    let photo_line = if has_photo {
        "（本份简历需要证件照位：头部右侧放 <img src=\"__PHOTO__\"/>）"
    } else {
        "（本份简历不需要照片位）"
    };
    let entries_json = serde_json::to_string_pretty(entries).unwrap_or_default();
    let profile_json = serde_json::to_string_pretty(profile).unwrap_or_default();
    format!(
        "{RESUME_CONTRACT}\n\n\
         ===== 设计范例（学习它的章节结构与配色，排版自由发挥）=====\n\
         {template_xml}\n{photo_line}\n\n\
         ===== 用户个人信息 =====\n{profile_json}\n\n\
         ===== 成果条目（唯一数据来源）=====\n{entries_json}"
    )
}
