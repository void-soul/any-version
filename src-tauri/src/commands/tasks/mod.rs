// 任务模块：一句话任务 + 父子大纲 + 三态（未开始/完成/归档）。
// 子表：日记（里程碑/关键点标记）、操作步骤画布节点、附件、操作日志；旧联系人表保留兼容。
// 数据存储使用独立 SQLite（~/.any-version/tasks.db），旧库首次打开直接重建。

pub mod attachments;
pub mod color;
pub mod commands;
pub mod contacts;
pub mod db;
pub mod logs;
pub mod models;
pub mod notes;
pub mod registry;
pub mod steps;

pub use commands::*;

#[cfg(test)]
mod tests;
