//! SigmaOS xtask (build task runner).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug)]
pub enum TaskError { InvalidTask(String), }
impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self { Self::InvalidTask(e) => write!(f, "invalid task: {e}"), }
    }
}
impl std::error::Error for TaskError {}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BuildTask { pub id: String, pub name: String, pub command: String, pub description: String }

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct XtaskConfig { pub tasks: BTreeMap<String, BuildTask> }

impl XtaskConfig {
    pub fn new() -> Self { Self { tasks: BTreeMap::new() } }
    pub fn add_task(&mut self, task: BuildTask) -> Result<(), TaskError> {
        if task.name.is_empty() { return Err(TaskError::InvalidTask("name empty".into())); }
        self.tasks.insert(task.id.clone(), task);
        Ok(())
    }
    pub fn list_tasks(&self) -> Vec<&BuildTask> { self.tasks.values().collect() }
    pub fn to_json(&self) -> Result<String, serde_json::Error> { serde_json::to_string_pretty(self) }
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> { serde_json::from_str(s) }
}

#[cfg(test)]
mod tests { use super::*; #[test] fn test_add_task() { let mut cfg = XtaskConfig::new(); cfg.add_task(BuildTask { id: "1".to_string(), name: "build".to_string(), command: "cargo build".to_string(), description: "Build project".to_string() }).unwrap(); assert_eq!(cfg.list_tasks().len(), 1); } }
