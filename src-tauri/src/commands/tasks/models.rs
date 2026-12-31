use serde::{Deserialize, Serialize};

/// 任务状态：只有未开始、完成、归档三种。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    NotStarted,
    Completed,
    Archived,
}

impl Default for TaskStatus {
    fn default() -> Self {
        TaskStatus::NotStarted
    }
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskStatus::NotStarted => "not_started",
            TaskStatus::Completed => "completed",
            TaskStatus::Archived => "archived",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            TaskStatus::NotStarted => "未开始",
            TaskStatus::Completed => "完成",
            TaskStatus::Archived => "归档",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "not_started" => Ok(TaskStatus::NotStarted),
            "completed" => Ok(TaskStatus::Completed),
            "archived" => Ok(TaskStatus::Archived),
            other => Err(format!("无效的任务状态: {other}")),
        }
    }

    pub fn from_db(s: &str) -> Self {
        Self::parse(s).unwrap_or(TaskStatus::NotStarted)
    }
}

/// 联系人角色：要找谁（contact）/ 谁负责（owner）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContactRole {
    Contact,
    Owner,
}

impl ContactRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            ContactRole::Contact => "contact",
            ContactRole::Owner => "owner",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ContactRole::Contact => "要找的人",
            ContactRole::Owner => "负责人",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "contact" => Ok(ContactRole::Contact),
            "owner" => Ok(ContactRole::Owner),
            other => Err(format!("无效的联系人角色: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItem {
    pub id: String,
    pub title: String,
    pub status: TaskStatus,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub scheduled_date: Option<String>,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub completed_at: Option<String>,
    /// 日记条数，查询时从 task_notes 聚合得到。
    #[serde(default)]
    pub note_count: i64,
    /// 里程碑日记条数。
    #[serde(default)]
    pub milestone_count: i64,
    /// 任务背景色（#rrggbb），None 表示不设背景色。
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskInput {
    pub title: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub scheduled_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskNote {
    pub id: String,
    pub task_id: String,
    pub content: String,
    pub note_date: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub is_milestone: bool,
    #[serde(default)]
    pub is_key_point: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStep {
    pub id: String,
    pub task_id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub text: String,
    pub sort_order: i64,
    #[serde(default)]
    pub pos_x: Option<f64>,
    #[serde(default)]
    pub pos_y: Option<f64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskContact {
    pub id: String,
    pub task_id: String,
    pub role: ContactRole,
    pub name: String,
    pub remark: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskAttachment {
    pub id: String,
    pub task_id: String,
    pub file_name: String,
    pub file_path: String,
    pub size_bytes: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskOperationLog {
    pub id: String,
    pub task_id: String,
    pub action: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetail {
    pub task: TaskItem,
    pub notes: Vec<TaskNote>,
    pub contacts: Vec<TaskContact>,
    pub steps: Vec<TaskStep>,
    pub attachments: Vec<TaskAttachment>,
    pub logs: Vec<TaskOperationLog>,
}
