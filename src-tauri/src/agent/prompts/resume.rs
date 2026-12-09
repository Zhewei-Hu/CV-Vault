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
成果条目，输出一份完整、精美的简历 HTML 文档。

硬性要求：
1. 只输出 HTML 代码本身，不要任何解释文字、不要用 markdown 代码块包裹。
2. 单文件自包含：CSS 写在 <style> 标签内，字体栈适配输出语言；中文使用
   "Microsoft YaHei","PingFang SC"，英文使用 Arial,Helvetica,sans-serif。
3. A4 打印友好：正文 max-width 760px 居中，白底，页边距合理，适合浏览器直接打印成 PDF。
4. 头部个人信息区：姓名大字 + 学校 / 专业 / 学历 / 年级一行 + 联系方式一行
   （电话 / 邮箱 / 现居地 / 政治面貌，缺失的省略）；
   若声明了需要照片，在个人信息头部右上角放 <img src="__PHOTO__"/> 作为证件照位
   （头部使用左右布局且顶部对齐，一寸照固定 width:25mm;height:35mm;object-fit:cover;
   不拉伸、不改变 25:35 比例、使用主题色细边框），否则不要出现图片标签。
5. 内置 XML 模板严格按其 <section> 顺序与标题组织章节；上传参考文件时参考其章节顺序，
   但只使用当前档案中有内容的章节；条目按时间倒序；空章节整章省略，bio 放在最前。
6. 每条目展示：标题加粗 + 右侧对齐日期 + 级别徽章 + 一句话描述；
   数据必须全部来自给定的 JSON，严禁编造或夸大数字。
7. 内置模板使用 <style primary> 主题色，上传参考文件则沿用它视觉上的主色：姓名、章节标题装饰
   （左侧竖条或下划线）、级别徽章、链接色等，整体克制专业。
8. 设计要比「普通模板」更讲究：适当的留白、字重对比（标题 600 / 正文 400）、
   行间节奏（条目间距 8~12px）、章节间分割线或留白分区。"#;

/// 输出语言是用户明确选择的全局要求，优先于模板原文及附加意见中的语言线索。
pub fn language_instruction(english: bool) -> &'static str {
    if english {
        r#"

===== 输出语言：English（英文版，最高优先级）=====
1. 生成自然、专业、可直接投递的英文简历。将个人简介、学校 / 专业 / 学历 / 年级、
   章节标题、成果标题、级别和描述准确翻译并改写为英文，不保留中文模板标题。
2. 姓名按档案原文保留；没有拼音或英文姓名时严禁自行编造。邮箱、电话、日期与数字不变。
3. 无可靠英文译名的专有名词可保留原文，不得虚构官方译名、经历、技能或资质。
4. HTML 根元素使用 lang="en-US"，正文使用英文字体栈，排版符合英文简历习惯。
5. 参考模板仅决定视觉结构；其语言文字不得覆盖当前用户选择。"#
    } else {
        r#"

===== 输出语言：中文（默认）=====
使用自然、专业的中文生成简历，HTML 根元素使用 lang="zh-CN"。"#
    }
}

/// 参考文件使用独立契约，不能继承内置模板的居中头部和自由设计规则。
const REFERENCE_RESUME_CONTRACT: &str = r#"你是简历版式复刻引擎，不是自由设计师。任务：
将用户上传的参考页面精确转换为当前用户的可编辑 HTML 简历。

硬性要求：
1. 只输出完整 HTML，不要解释、不要 markdown。CSS 内联或放在 <style> 中，不引用外部资源。
2. 参考页面图是版式最高依据。必须保留页面骨架：分栏数量与顺序、栏宽比例、全高色块、
   大标题位置、姓名与联系方式所在区域、章节所在栏、顺序、留白、分割线和装饰风格。
3. 禁止把侧栏改成顶部区域，禁止把照片、姓名或联系方式移到参考图之外的位置，
   禁止额外创造顶部个人资料区、卡片、图标、进度圈或参考图没有的设计。
4. 保持参考图的配色、字体层级、标题文字（例如 RESUME）和栏内对齐方式。
   图标可用简洁 CSS / 字符近似，但不得改变整体结构。
5. 若当前用户有照片，只能在参考图原照片位置放 <img src="__PHOTO__"/>，
   使用原占位框尺寸与 object-fit:cover；没有照片时移除图片但保留其他布局。
6. 当前档案与成果是唯一内容来源。参考文件里的姓名、学校、经历、日期、证书、技能百分比等
   均为示例，严禁复制或编造。空章节省略，但页面骨架与全高侧栏必须保留。
7. A4 打印友好：白底、正文 max-width 760px 居中、合理页边距；侧栏背景相对页面保持原高度。
8. 若提供“已固定版式 HTML”，必须原样保留其 <style>、CSS 类、布局容器和区域位置，
   只更新文字内容并按既有条目结构增删同类条目，不重新设计。
9. 每次相同输入必须产生相同结构，不使用随机配色、随机布局或替代方案。"#;

/// 内置 XML 模板通道：保留原有设计范例提示词与经典渲染数据源。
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

/// 用户参考文件通道：只学习页面图风格，当前档案才是唯一数据来源。
pub fn build_reference_resume_prompt(
    entries: &[Entry],
    profile: &HashMap<String, String>,
    has_photo: bool,
    reference_text: Option<&str>,
    reference_layout: Option<&str>,
    base_html: Option<&str>,
) -> String {
    let photo_line = if has_photo {
        "当前简历有照片：只能在参考图的原照片位置使用 __PHOTO__，不得移动到右上角或其他区域。"
    } else {
        "当前简历无照片：移除参考照片，其他布局保持不变。"
    };
    let reference_text = reference_text.unwrap_or("").trim();
    let reference_layout = reference_layout.unwrap_or("").trim();
    let fixed_layout = base_html
        .map(str::trim)
        .filter(|html| !html.is_empty())
        .map(|html| format!("\n\n===== 已固定版式 HTML（结构不得改变，只更新内容）=====\n{html}"))
        .unwrap_or_default();
    let entries_json = serde_json::to_string_pretty(entries).unwrap_or_default();
    let profile_json = serde_json::to_string_pretty(profile).unwrap_or_default();
    format!(
        "{REFERENCE_RESUME_CONTRACT}\n\n\
         ===== 自动布局检测（必须与页面图共同遵守）=====\n{reference_layout}\n\
         {photo_line}\n\
         参考文件可提取文字（仅用于理解结构，不是数据来源）：\n{reference_text}\n\n\
         ===== 当前用户个人信息（唯一档案来源）=====\n{profile_json}\n\n\
         ===== 当前用户成果条目（唯一经历来源）=====\n{entries_json}\
         {fixed_layout}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_contract_requires_translation_without_inventing_names() {
        let prompt = language_instruction(true);
        assert!(prompt.contains("English"));
        assert!(prompt.contains("翻译并改写为英文"));
        assert!(prompt.contains("lang=\"en-US\""));
        assert!(prompt.contains("严禁自行编造"));
    }

    #[test]
    fn chinese_contract_is_the_default() {
        let prompt = language_instruction(false);
        assert!(prompt.contains("输出语言：中文"));
        assert!(prompt.contains("lang=\"zh-CN\""));
    }
}
