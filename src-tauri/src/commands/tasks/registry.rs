//! 任务模块命令注册表。
//!
//! 独立路由命令以 `tasks_` 开头的 IPC，避免继续膨胀 `app_commands.rs` 存量基线。
//! `module_policy::owners()` 会读取本文件把命令映射到 `tasks` 模块禁用闸。
use tauri::{ipc::Invoke, Wry};

pub fn route<F>(base: F) -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static
where
    F: Fn(Invoke<Wry>) -> bool + Send + Sync + 'static,
{
    let tasks_dispatch: fn(Invoke<Wry>) -> bool = tauri::generate_handler![
        crate::commands::tasks::commands::tasks_init,
        crate::commands::tasks::commands::tasks_list_all,
        crate::commands::tasks::commands::tasks_get_detail,
        crate::commands::tasks::commands::tasks_create,
        crate::commands::tasks::commands::tasks_update_title,
        crate::commands::tasks::commands::tasks_set_status,
        crate::commands::tasks::commands::tasks_set_parent,
        crate::commands::tasks::commands::tasks_set_date,
        crate::commands::tasks::commands::tasks_set_color,
        crate::commands::tasks::commands::tasks_reorder,
        crate::commands::tasks::commands::tasks_delete,
        crate::commands::tasks::notes::tasks_add_note,
        crate::commands::tasks::notes::tasks_update_note,
        crate::commands::tasks::notes::tasks_delete_note,
        crate::commands::tasks::contacts::tasks_add_contact,
        crate::commands::tasks::contacts::tasks_remove_contact,
        crate::commands::tasks::steps::tasks_add_step,
        crate::commands::tasks::steps::tasks_update_step,
        crate::commands::tasks::steps::tasks_set_step_pos,
        crate::commands::tasks::steps::tasks_reset_step_positions,
        crate::commands::tasks::steps::tasks_remove_step,
        crate::commands::tasks::steps::tasks_import_contacts_to_steps,
        crate::commands::tasks::attachments::tasks_add_attachments,
        crate::commands::tasks::attachments::tasks_remove_attachment,
        crate::commands::tasks::attachments::tasks_open_attachment,
        crate::commands::tasks::attachments::tasks_reveal_attachment,
    ];
    move |invoke| {
        if invoke.message.command().starts_with("tasks_") {
            tasks_dispatch(invoke)
        } else {
            base(invoke)
        }
    }
}
