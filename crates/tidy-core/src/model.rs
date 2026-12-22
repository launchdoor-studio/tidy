use crate::error::Result;
use crate::time::parse_duration;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Calendar {
    pub id: String,
    pub name: String,
    pub color: String,
    pub sort: i64,
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Manual,
    Job,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Check {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Snippet {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Link {
    #[serde(default)]
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IfMissed {
    /// Run once if within the grace period, otherwise mark as missed.
    Run,
    /// Never run late.
    Skip,
    /// Run once however late it is.
    Always,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub run: String,
    pub with: Option<String>,
    pub args: Vec<String>,
    /// `None` means the value is hidden (in output) or missing (after a restore).
    pub env: BTreeMap<String, Option<String>>,
    pub cwd: Option<String>,
    pub timeout: i64,
    pub retries: u32,
    pub retry_delay: i64,
    pub if_missed: IfMissed,
    pub grace: i64,
    pub notify_success: bool,
    pub notify_failure: bool,
}

impl Default for Job {
    fn default() -> Self {
        Job {
            run: String::new(), with: None, args: vec![], env: BTreeMap::new(), cwd: None,
            timeout: 3600, retries: 0, retry_delay: 30, if_missed: IfMissed::Run, grace: 3600,
            notify_success: true, notify_failure: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub path: String,
    pub linked: bool,
    pub size: i64,
    pub exists: bool,
    #[serde(skip)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub key: Option<String>,
    pub calendar_id: String,
    pub calendar: String,
    pub kind: Kind,
    pub title: String,
    pub notes: String,
    /// Local wall-clock time in `tz`; `None` while unscheduled.
    pub start: Option<String>,
    pub tz: String,
    /// Minutes.
    pub duration: i64,
    pub all_day: bool,
    pub repeat: Option<String>,
    /// Minutes before the start.
    pub remind: Vec<i64>,
    pub checklist: Vec<Check>,
    pub copy: Vec<Snippet>,
    pub links: Vec<Link>,
    pub job: Option<Job>,
    pub enabled: bool,
    pub attachments: Vec<Attachment>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip)]
    pub cursor: String,
}

impl Event {
    /// Hides secret values before an event leaves the core.
    pub fn masked(mut self) -> Self {
        if let Some(j) = &mut self.job {
            j.env.values_mut().for_each(|v| *v = None);
        }
        self
    }
}

/// Per-occurrence state. One-off and unscheduled events use the key "once".
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Occ {
    pub event_id: String,
    pub key: String,
    pub status: String,
    pub moved_to: Option<String>,
    pub snoozed_until: Option<String>,
    pub done_at: Option<String>,
    pub checked: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Unscheduled, Upcoming, Snoozed, Overdue, Done, Skipped, Paused,
    Running, Succeeded, Failed, Missed, Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    /// `event@key`, accepted anywhere the CLI takes an event.
    pub r#ref: String,
    pub event_id: String,
    pub occurrence: String,
    pub calendar_id: String,
    pub calendar: String,
    pub kind: Kind,
    pub title: String,
    pub start: Option<String>,
    pub end: Option<String>,
    pub local: Option<String>,
    pub tz: String,
    pub all_day: bool,
    pub repeat: Option<String>,
    pub moved: bool,
    pub status: Status,
    pub snoozed_until: Option<String>,
    pub done_at: Option<String>,
    pub checked: Vec<String>,
    pub checklist_total: usize,
    pub attachments: i64,
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub event_id: String,
    pub title: String,
    pub scheduled_for: Option<String>,
    pub trigger: String,
    pub attempt: i64,
    pub status: String,
    pub exit_code: Option<i64>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub error: Option<String>,
    pub log: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub id: i64,
    pub kind: String,
    pub event_id: Option<String>,
    pub occurrence: Option<String>,
    pub title: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    This,
    Following,
    #[default]
    All,
}

impl std::str::FromStr for Scope {
    type Err = crate::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "this" => Ok(Scope::This),
            "following" => Ok(Scope::Following),
            "all" => Ok(Scope::All),
            _ => crate::error::invalid("Scope must be this, following or all."),
        }
    }
}

/// A duration given as "10m" or a bare number in the field's own unit.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Dur {
    Num(i64),
    Text(String),
}

impl Dur {
    pub fn minutes(&self) -> Result<i64> {
        match self {
            Dur::Num(n) if *n >= 0 => Ok(*n),
            Dur::Num(_) => crate::error::invalid("A duration can't be negative."),
            Dur::Text(s) => {
                let secs = parse_duration(s)?;
                if secs % 60 != 0 {
                    return crate::error::invalid(format!("\"{s}\" must be a whole number of minutes."));
                }
                Ok(secs / 60)
            }
        }
    }
    pub fn seconds(&self) -> Result<i64> {
        match self {
            Dur::Num(n) if *n >= 0 => Ok(*n),
            Dur::Num(_) => crate::error::invalid("A duration can't be negative."),
            Dur::Text(s) => parse_duration(s),
        }
    }
}

/// Distinguishes an absent field from an explicit null.
fn double<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CheckInput {
    Text(String),
    Item(Check),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AttachInput {
    Path(String),
    Full {
        path: String,
        #[serde(default)]
        link: bool,
    },
}

/// The one input shape shared by the UI, CLI flags and `tidy apply`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EventPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Calendar id or name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calendar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(deserialize_with = "double", skip_serializing_if = "Option::is_none")]
    pub at: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<Dur>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_day: Option<bool>,
    #[serde(deserialize_with = "double", skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remind: Option<Vec<Dur>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checklist: Option<Vec<CheckInput>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy: Option<Vec<Snippet>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<Link>>,
    /// Replaces the attachment list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attach: Option<Vec<AttachInput>>,
    /// Null turns a job back into a manual task.
    #[serde(deserialize_with = "double", skip_serializing_if = "Option::is_none")]
    pub job: Option<Option<JobPatch>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JobPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(deserialize_with = "double", skip_serializing_if = "Option::is_none")]
    pub with: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// Replaces the set of variables. A null value keeps the stored one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<BTreeMap<String, Option<String>>>,
    #[serde(deserialize_with = "double", skip_serializing_if = "Option::is_none")]
    pub cwd: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<Dur>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retries: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_delay: Option<Dur>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub if_missed: Option<IfMissed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grace: Option<Dur>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_success: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_failure: Option<bool>,
}
