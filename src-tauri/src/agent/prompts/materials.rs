//! 申请材料通道：通知 + 真实档案 → 结构化材料对应关系 + 申请书。
//! 模型只负责语义匹配和写作；附件读取、缺项判断与 ZIP 由 Rust 确定性完成。

use crate::db::Entry;
use std::collections::HashMap;

const MATERIALS_CONTRACT: &str = r#"你是「履历保险库」的材料整理助手。
根据用户的申请通知（或需求）、个人信息和成果档案，提炼所需材料并起草申请书。

只输出一个合法 JSON 对象，不要 Markdown 围栏或额外解释：
{
  "application": "完整申请书 Markdown 文本",
  "materials": [
    {
      "name": "材料名称",
      "entryId": "与之对应的档案 id；没有对应档案时为 null",
      "note": "已有材料写关键依据；缺项写具体补充动作"
    }
  ]
}

材料规则：
1. 覆盖通知明确要求的材料，再补充与评审直接相关的高价值证明。
2. entryId 只能原样引用给定档案中的 id，禁止编造。档案没有对应内容时填 null。
3. 即使某条档案有 entryId，也不代表证明文件一定存在；文件状态由系统判断，你不要输出状态。
4. 学业成绩只汇总为一项「本科成绩单 / 学业成绩汇总」，不要逐门课程列材料。
5. 竞赛、科研、证书、实习、志愿服务等按通知要求选择最相关的档案，不堆砌无关内容。
6. 缺少通知要求的身份证明、申请表、排名证明等，也要列出并说明如何补齐。

申请书规则：
- 中文正式语气，800~1000 字；奖学金写申请理由，保研写个人陈述，求职写自荐信。
- 只使用档案里的真实成果、数字和级别，严禁编造。
- 开头称呼与落款优先按通知推断，否则用「尊敬的评审老师」。
- 按学业表现、科研竞赛、实践与服务、总结表态组织自然段。
- application 中使用 \n 换行，不要包含 JSON 之外的文字。"#;

pub fn build_materials_prompt(
    entries: &[Entry],
    profile: &HashMap<String, String>,
    notice_text: &str,
) -> String {
    let entries_json = serde_json::to_string_pretty(entries).unwrap_or_default();
    let profile_json = serde_json::to_string_pretty(profile).unwrap_or_default();
    format!(
        "{MATERIALS_CONTRACT}\n\n\
         ===== 用户输入的通知 / 需求 =====\n{notice_text}\n\n\
         ===== 个人信息 =====\n{profile_json}\n\n\
         ===== 成果档案（entryId 只能从这里引用）=====\n{entries_json}"
    )
}
