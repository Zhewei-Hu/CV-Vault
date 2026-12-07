//! 提示词工程目录：智能体的「说明书」按通道拆分，方便单独调优。
//!
//! - register.rs  登记对话提示词：契约 / 分类规范 / 校验规则 / 少样本 /
//!                档案·个人信息·知识·技能注入，是智能体的大脑说明书
//! - polish.rs    简历润色提示词：一次性改写通道，独立于对话回路
//!
//! 优化提示词时只动对应文件，互不影响。

pub mod materials;
pub mod polish;
pub mod register;
pub mod resume;
