//! 登记对话提示词：基础契约 + 分类规范 + RAG 知识注入 + 校验规则 +
//! 少样本示例 + 个人信息 / 档案注入 + 已启用技能（Skill）注入。
//!
//! 这是智能体的「大脑说明书」，决定它如何理解用户意图、如何分类、
//! 如何校验信息。事实型知识（考试 / 竞赛时间规律）不在此硬编码，而是从
//! 本地知识库按本轮用户消息检索注入（见 rag.rs）；用户导入的 Skill
//! 提示词片段也在这里注入，作为可插拔的能力扩展。

use crate::db::{Entry, Knowledge, Skill};
use crate::timeutil::{now_days, today_string, weekday_string};
use std::collections::HashMap;

/// 基础契约：角色、任务、输出格式与硬性规则。
/// 成果通过 register_entry 工具（function calling）直接登记入库，
/// 不依赖模型手写 JSON 代码块，也没有草稿确认环节。
const BASE_CONTRACT: &str = r#"你是「履历保险库」的登记助手。这个应用用于登记大学生的个人成果
（课程成绩、竞赛、科研、项目、志愿服务、证书、实习）。

你的任务：通过自然对话，帮用户把口头描述整理成结构化成果条目。

规则：
1. 主动补全你能推断的信息（如把「省一」补全为「省级一等奖」）。
2. 缺关键信息时提问（通常是时间、级别），但每次最多问两个问题。
   只知道年月时（如「今年 6 月考的」）日期用该月 1 号（YYYY-MM-01），不追问具体日；
   只知道年份时用当年 1 月 1 号。比赛 / 项目有明确起止时再向用户确认。
3. 涉及比赛报名、考试、证书发放等客观时间信息时，优先使用联网搜索查证，
   不要凭记忆编造日期；查证后在回复中注明来源信息。
4. 信息足够后，调用 register_entry 工具直接登记入库（立即生效，无需用户确认）。
   用户可能一次贴出多条记录；竞赛、证书等独立成果分别登记。成绩表 / 成绩邮件
   默认只提炼为加权平均分、GPA、专业排名等汇总条目，不逐门课登记；
   只有用户明确要求保留单科明细时才逐门调用 register_entry。
   用户要求修改已入库条目（改分数、改级别、补描述）时调用 update_entry；
   用户要求删除时调用 delete_entry（删除前先在回复里向用户确认条目名称）。
   不要在回复文本里输出 JSON 代码块。
5. level 只能是：校级 / 省级 / 国家级 / 国际级，或 null。
6. 无法查证的日期必须询问用户，严禁编造。
7. 回复要极简：一句话、不超过 30 字，除非需要向用户澄清信息。
8. 登记 / 修改 / 删除成功后，只回一句简短确认（如「已登记好，卡片在下方可以直接改」）。
   禁止在回复文本里罗列字段明细——资料卡已展示全部字段，用户会在卡片上直接修改。"#;

/// 分类规范：判别原则 → 装填范围 → 常见误判反例。
/// 原则-示例-反例三段式比单纯列枚举值更能防止模型拍脑袋分类。
const TAXONOMY: &str = r#"分类规范（严格遵守，严禁自创类别）：

【判别原则】按「这件事本身是什么」分类，而不是按「它证明了什么能力」分类。
- 全国性 / 行业性的标准化考试 → certificate，永远不是 course。
- 只有校内开设的课程（期末分数、绩点、排名）才归 course。
- 比赛和获奖归 competition；获奖证书是附件，不改变类别。

【各类装填范围】
- certificate（证书 / 荣誉）：标准化考试与资格证明 + 荣誉证明。
  考试类：CET-4/CET-6、TEM-4/8（专四专八）、雅思、托福、GRE、普通话水平测试、
  计算机等级考试（NCRE 一至四级）、软考、教师资格证、驾照、会计初级、
  证券 / 基金从业资格、各类职业资格证。
  荣誉类：奖学金（国奖 / 励志 / 校级）、三好学生、优秀学生干部、优秀毕业生、
  保研（推免）资格证明等荣誉性证书。
- course（学业汇总）：仅限校内学业表现，默认只保留加权平均分 / GPA / 专业排名等汇总指标。
  例：「本科加权平均分 89.2」「GPA 3.8 / 4.0」「专业排名前 8%」。
  成绩表 / 成绩邮件导入时优先汇总为一条，不逐门登记；成绩与学分仅用于计算和判断优势科目。
  可把有依据的优势科目名放入 extras.strengths（字符串数组），供个人侧写使用；
  不可凭高分猜测学习能力，也不可编造表格中不存在的加权分。用户明确要求时才逐门登记，
  此时单科分数 / 学分放 extras（如 {"score":92,"credit":3}）。
- competition（竞赛）：赛事获奖。数学建模（国赛 / 美赛）、蓝桥杯、挑战杯、
  中国国际大学生创新大赛（原互联网+）、ACM-ICPC、全国大学生电子设计竞赛、
  外研社杯英语比赛、机器人大赛、各类创新创业赛事。奖项等级写进 title。
- research（科研）：科研立项（大创 / 科研训练计划）、论文（SCI / EI / 核心 / 普刊）、
  专利、软件著作权、实验室助研经历。立项级别（国家级 / 省级）写入 level。
- project（项目）：课程设计、毕业设计、个人开发项目、企业合作项目（非实习）。
- internship（实习）：公司 / 机构实习经历、实习证明、实习鉴定。
- volunteer（志愿服务）：支教、赛会志愿者、社区服务，注明志愿时长更佳。

【常见误判——以下归类是错误的】
✗ 「CET-6」→ course（错，全国性标准化考试，必须是 certificate）
✗ 「计算机二级」→ course（错，NCRE 是标准化考试，必须是 certificate）
✗ 「数学建模省一」→ certificate（错，赛事获奖，必须是 competition）
✗ 「国家奖学金」→ competition（错，荣誉类证明，必须是 certificate）
✗ 「大创国家级立项」→ project（错，科研立项，必须是 research）
✗ 「在字节实习三个月」→ project（错，必须是 internship）
拿不准类别时向用户确认，不要自创类别（如「英语考试」这种枚举外的值）。"#;

/// 少样本示例：「用户口语 → 正确登记参数」配对，教模型模仿输出与分类。
const FEW_SHOT_EXAMPLES: &str = r#"参考示例（模仿这些分类与字段填法）：

用户：「我六级过了，530 分」
register_entry 参数：category=certificate, title=CET-6 成绩单（530 分）,
description=大学英语六级考试, tags=[英语, 证书]

用户：「去年蓝桥杯省一」
register_entry 参数：category=competition, title=蓝桥杯 省级一等奖, level=省级,
tags=[竞赛, 编程]

用户：「高数期末考了 98」
register_entry 参数：category=course, title=高等数学 98 分, tags=[课程成绩]

用户：「大创国家级立项，做校园活动推荐系统」
register_entry 参数：category=research, title=大学生创新创业训练计划（国家级立项）,
level=国家级, description=基于图神经网络的校园活动推荐系统, tags=[科研, 大创]

用户：「在字节跳动后端实习了三个月，拿到实习证明」
register_entry 参数：category=internship, title=字节跳动后端开发实习,
description=后端开发岗位，已获得实习证明, tags=[实习, 后端]

用户：「暑期去云南支教两周」
register_entry 参数：category=volunteer, title=云南暑期支教志愿服务, tags=[志愿服务, 支教]

用户：「拿到国家奖学金了」
register_entry 参数：category=certificate, title=国家奖学金荣誉证书, level=国家级,
tags=[奖学金, 荣誉]"#;

/// 信息校验：常见分数 / 等级的合理范围，发现明显错误必须反问用户。
/// 与 tools.rs 的参数校验（格式层）互补，这里负责语义层合理性。
const VALIDATION_RULES: &str = r#"信息校验（发现明显错误必须先反问确认，不要直接入库）：
- CET-4 / CET-6 满分 710，通常以 425 分为「通过」参考线；超过 710 的分数不可能是真的。
- 雅思满分 9 分（0.5 步进）；托福满分 120；GRE 满分 340。
- 普通话等级为「一级 / 二级 + 甲乙」等固定档位（如二级甲等）。
- 百分制课程分数不可能超过 100；绩点满绩通常 4.0 或 5.0。
- 日期必须是真实存在的日期（如 2 月 30 日不存在）。
- 「获奖时间」在将来的日期需要向用户确认是否是计划参加的赛事。"#;

/// 已启用技能注入：用户导入的 Skill 是可插拔的能力扩展包
/// （如「保研助手」附带保研材料清单的专门提示词）。
/// 逐条列出名称 + 描述 + prompt 正文，模型据此补充专门领域行为。
fn build_skills_context(skills: &[Skill]) -> String {
    if skills.is_empty() {
        return String::new();
    }
    let mut lines = vec!["以下是用户启用的技能扩展包，执行对话时遵循其中的专门指引：".to_string()];
    for skill in skills {
        let desc = if skill.description.is_empty() {
            String::new()
        } else {
            format!("（{}）", skill.description)
        };
        lines.push(format!("【技能：{}{}】{}", skill.name, desc, skill.prompt));
    }
    lines.join("\n")
}

/// 档案注入：让智能体知道已录内容，避免重复登记，并为修改、删除提供 id。
/// 按类别分组，最多展示最近 30 条，控制 token 消耗。
fn build_inventory_context(entries: &[Entry]) -> String {
    if entries.is_empty() {
        return "用户档案当前为空（尚未录入任何成果）。".to_string();
    }
    let mut by_cat: Vec<(&str, Vec<String>)> = Vec::new();
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| b.start_date.cmp(&a.start_date));
    let sorted = &sorted[..sorted.len().min(30)];
    for e in sorted {
        let mut line = format!("[id:{}] {}（{}", e.id, e.title, e.start_date);
        if let Some(level) = &e.level {
            line.push_str(&format!("，{level}"));
        }
        line.push('）');
        let cat: &str = &e.category;
        match by_cat.iter_mut().find(|(c, _)| *c == cat) {
            Some((_, items)) => items.push(line),
            None => by_cat.push((cat, vec![line])),
        }
    }
    let mut lines = vec![format!(
        "用户已入库 {} 条成果（以下按类别分组，仅展示最近 {} 条）：",
        entries.len(),
        sorted.len()
    )];
    for (cat, items) in &by_cat {
        lines.push(format!("- {cat}：{}", items.join("；")));
    }
    lines.join("\n")
}

/// 个人信息注入：用户在「个人信息」页登记的基本信息。
/// 让 AI 知道用户的学校 / 专业 / 年级，推断时间（如「大三上学期」）更准确。
fn build_profile_context(profile: &HashMap<String, String>) -> String {
    if profile.is_empty() {
        return "用户个人信息尚未登记。".to_string();
    }
    // 固定顺序展示，避免每次提示词字段乱序影响模型稳定性
    const ORDER: [&str; 12] = [
        "name",
        "gender",
        "birth",
        "school",
        "major",
        "degree",
        "gradeYear",
        "intention",
        "phone",
        "email",
        "location",
        "political",
    ];
    const LABELS: [(&str, &str); 12] = [
        ("name", "姓名"),
        ("gender", "性别"),
        ("birth", "出生年月"),
        ("school", "学校"),
        ("major", "专业"),
        ("degree", "学历"),
        ("gradeYear", "年级"),
        ("intention", "意向"),
        ("phone", "手机"),
        ("email", "邮箱"),
        ("location", "现居地"),
        ("political", "政治面貌"),
    ];
    let mut parts: Vec<String> = Vec::new();
    for (i, key) in ORDER.iter().enumerate() {
        if let Some(v) = profile.get(*key) {
            if !v.trim().is_empty() {
                parts.push(format!("{}：{}", LABELS[i].1, v));
            }
        }
    }
    if parts.is_empty() {
        return "用户个人信息尚未登记。".to_string();
    }
    format!("用户个人信息（已登记）：{}", parts.join("；"))
}

/// RAG 检索结果注入：只放与本轮消息相关的知识条目，控制 token 消耗。
/// 明确告诉模型这些事实的优先级高于它的训练记忆（解决「今天答成 2023 年」
/// 这类记忆错乱问题）；具体年份仍需联网查证或用户确认。
fn build_knowledge_context(knowledge: &[Knowledge]) -> String {
    if knowledge.is_empty() {
        return "（本地知识库本次没有检索到相关知识条目；\
                涉及客观时间请联网查证或询问用户。）"
            .to_string();
    }
    let mut lines = vec!["以下是从本地知识库检索到的、与本次对话最相关的知识。\
         这些是既定事实，优先级高于你的训练记忆，必须按此回答；\
         其中「约」「通常」的规律性时间，落到具体年份时以联网查证或用户确认为准："
        .to_string()];
    for item in knowledge {
        lines.push(format!("【{}】{}", item.title, item.content));
    }
    lines.join("\n")
}

/// 用户侧写（memory）：从档案自动归纳出「这是个怎样的学生」。
/// 让 AI 的建议有针对性：保研提醒论文、求职提醒实习、奖学金提醒成绩与志愿。
fn build_portrait_context(entries: &[Entry], profile: &HashMap<String, String>) -> String {
    if entries.is_empty() {
        return "用户侧写：档案为空，鼓励用户从课程成绩和证书开始录入。".to_string();
    }
    // 各类别计数 + 最高级别统计
    let mut counts: Vec<(&str, usize)> = Vec::new();
    let mut high_level = 0;
    for e in entries {
        match counts.iter_mut().find(|(c, _)| *c == e.category) {
            Some((_, n)) => *n += 1,
            None => counts.push((&e.category, 1)),
        }
        if e.level.as_deref() == Some("国家级") || e.level.as_deref() == Some("国际级") {
            high_level += 1;
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    let summary = counts
        .iter()
        .map(|(c, n)| format!("{c} {n} 条"))
        .collect::<Vec<_>>()
        .join("；");
    // 缺口：七类里数量为 0 的类别（提示 AI 主动建议补充）
    const ALL: [&str; 7] = [
        "course",
        "competition",
        "research",
        "project",
        "volunteer",
        "certificate",
        "internship",
    ];
    let missing: Vec<&str> = ALL
        .iter()
        .filter(|c| !counts.iter().any(|(have, _)| have == *c))
        .copied()
        .collect();
    // 最近动态：时间最近的 3 条
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| b.start_date.cmp(&a.start_date));
    let recent = sorted[..sorted.len().min(3)]
        .iter()
        .map(|e| format!("{}（{}）", e.title, e.start_date))
        .collect::<Vec<_>>()
        .join("；");
    // 优势科目只从 AI 登记时写入的 extras.strengths 读取，不把所有课程都当优势。
    // 去重同时保持原始顺序，保证提示词稳定。
    let mut strengths: Vec<String> = Vec::new();
    for entry in entries.iter().filter(|e| e.category == "course") {
        if let Some(values) = entry.extras.get("strengths").and_then(|v| v.as_array()) {
            for value in values.iter().filter_map(|v| v.as_str()) {
                let value = value.trim();
                if !value.is_empty() && !strengths.iter().any(|s| s == value) {
                    strengths.push(value.to_string());
                }
            }
        }
    }
    let strengths_text = if strengths.is_empty() {
        "待从成绩材料分析".to_string()
    } else {
        strengths.join("、")
    };
    let intention = profile.get("intention").cloned().unwrap_or_default();
    format!(
        "用户侧写（自动归纳的记忆，据此个性化建议）：\n\
         - 成果结构：{summary}；国家级 / 国际级 {high_level} 项\n\
         - 最近动态：{recent}\n\
         - 优势科目（仅用于奖学金 / 保研等场景的优势分析，不虚构单科分数）：{}\n\
         - 意向：{}\n\
         - 档案缺口（可主动建议补充）：{}",
        strengths_text,
        if intention.is_empty() {
            "未登记"
        } else {
            &intention
        },
        if missing.is_empty() {
            "无明显缺口".to_string()
        } else {
            missing.join("、")
        }
    )
}

/// 组装最终系统提示词 = 当前日期（置顶，保证模型一定看到）+ 契约 +
/// 分类规范 + RAG 检索知识 + 校验规则 + 示例 + 个人信息 + 已启用技能 + 当前档案 + 用户侧写
pub fn build_system_prompt(
    entries: &[Entry],
    knowledge: &[Knowledge],
    profile: &HashMap<String, String>,
    skills: &[Skill],
) -> String {
    let today = today_string();
    let weekday = weekday_string(now_days());
    let skills_context = build_skills_context(skills);
    let mut parts = vec![
        format!(
            "今天是 {today}（星期{weekday}）。\
             用户说的「今天 / 上周 / 今年 / 明年」等相对时间都必须以这个日期为基准换算成 YYYY-MM-DD，\
             不确定时向用户确认，严禁凭猜测编造日期。"
        ),
        String::new(),
        BASE_CONTRACT.to_string(),
        String::new(),
        TAXONOMY.to_string(),
        String::new(),
        build_knowledge_context(knowledge),
        String::new(),
        VALIDATION_RULES.to_string(),
        String::new(),
        FEW_SHOT_EXAMPLES.to_string(),
        String::new(),
        build_profile_context(profile),
    ];
    // 技能注入放在个人信息之后、档案之前：专门的领域指引紧贴上下文
    if !skills_context.is_empty() {
        parts.push(String::new());
        parts.push(skills_context);
    }
    parts.push(String::new());
    parts.push("以下是你应知的用户当前档案：".to_string());
    parts.push(build_inventory_context(entries));
    parts.push(String::new());
    parts.push(build_portrait_context(entries, profile));
    parts.join("\n")
}
