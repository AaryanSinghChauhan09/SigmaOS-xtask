//! SigmaOS xtask — build task runner.
//!
//! Declarative build tasks with dependency ordering: `run` executes a
//! task's shell command, `run_all` executes the whole graph in
//! topological order, failing fast on the first error.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::process::Command;

/// Errors produced by the task runner.
#[derive(Debug)]
pub enum TaskError {
    InvalidTask(String),
    UnknownTask(String),
    Cycle(String),
    Io(std::io::Error),
    Failed {
        task: String,
        code: Option<i32>,
        stderr: String,
    },
}
impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTask(e) => write!(f, "invalid task: {e}"),
            Self::UnknownTask(e) => write!(f, "unknown task: {e}"),
            Self::Cycle(e) => write!(f, "dependency cycle: {e}"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::Failed { task, code, stderr } => {
                write!(f, "task {task} failed (code {code:?}): {stderr}")
            }
        }
    }
}
impl std::error::Error for TaskError {}
impl From<std::io::Error> for TaskError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// A single build task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildTask {
    pub id: String,
    pub name: String,
    /// Shell command executed via `sh -c`.
    pub command: String,
    pub description: String,
    /// Task ids that must complete before this one.
    #[serde(default)]
    pub depends_on: Vec<String>,
}

/// Outcome of running one task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskResult {
    pub task_id: String,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct XtaskConfig {
    pub tasks: BTreeMap<String, BuildTask>,
    /// Working directory tasks run in (defaults to config dir).
    #[serde(default)]
    pub workdir: Option<PathBuf>,
}

impl XtaskConfig {
    pub fn new() -> Self {
        Self {
            tasks: BTreeMap::new(),
            workdir: None,
        }
    }
    pub fn add_task(&mut self, task: BuildTask) -> Result<(), TaskError> {
        if task.name.is_empty() || task.command.is_empty() {
            return Err(TaskError::InvalidTask(
                "name and command are required".into(),
            ));
        }
        if self.tasks.contains_key(&task.id) {
            return Err(TaskError::InvalidTask(format!(
                "duplicate task id: {}",
                task.id
            )));
        }
        self.tasks.insert(task.id.clone(), task);
        Ok(())
    }
    pub fn list_tasks(&self) -> Vec<&BuildTask> {
        self.tasks.values().collect()
    }

    /// Topologically sort all tasks so dependencies run first.
    /// Returns ids in execution order. Errors on cycles and missing
    /// dependency references.
    pub fn execution_order(&self) -> Result<Vec<String>, TaskError> {
        let mut order = Vec::with_capacity(self.tasks.len());
        let mut visited: BTreeSet<String> = BTreeSet::new();
        let mut visiting: BTreeSet<String> = BTreeSet::new();

        fn visit(
            id: &str,
            tasks: &BTreeMap<String, BuildTask>,
            visited: &mut BTreeSet<String>,
            visiting: &mut BTreeSet<String>,
            order: &mut Vec<String>,
        ) -> Result<(), TaskError> {
            if visited.contains(id) {
                return Ok(());
            }
            if !visiting.insert(id.to_string()) {
                return Err(TaskError::Cycle(id.to_string()));
            }
            let task = tasks
                .get(id)
                .ok_or_else(|| TaskError::UnknownTask(id.to_string()))?;
            for dep in &task.depends_on {
                visit(dep, tasks, visited, visiting, order)?;
            }
            visiting.remove(id);
            visited.insert(id.to_string());
            order.push(id.to_string());
            Ok(())
        }

        // Deterministic: iterate sorted ids (BTreeMap already sorted).
        for id in self.tasks.keys() {
            visit(id, &self.tasks, &mut visited, &mut visiting, &mut order)?;
        }
        Ok(order)
    }

    /// Run a single task, returning captured output.
    pub fn run(&self, id: &str) -> Result<TaskResult, TaskError> {
        let task = self
            .tasks
            .get(id)
            .ok_or_else(|| TaskError::UnknownTask(id.to_string()))?;
        self.run_task(task)
    }

    /// Run all tasks in dependency order. Stops at first failure
    /// (fail-fast).
    pub fn run_all(&self) -> Result<Vec<TaskResult>, TaskError> {
        let order = self.execution_order()?;
        let mut results = Vec::with_capacity(order.len());
        for id in order {
            let task = self.tasks.get(&id).unwrap();
            let res = self.run_task(task)?;
            results.push(res);
        }
        Ok(results)
    }

    fn run_task(&self, task: &BuildTask) -> Result<TaskResult, TaskError> {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(&task.command);
        if let Some(dir) = &self.workdir {
            cmd.current_dir(dir);
        }
        let out = cmd.output()?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        if out.status.success() {
            Ok(TaskResult {
                task_id: task.id.clone(),
                success: true,
                stdout,
                stderr,
            })
        } else {
            Err(TaskError::Failed {
                task: task.id.clone(),
                code: out.status.code(),
                stderr,
            })
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, cmd: &str, deps: &[&str]) -> BuildTask {
        BuildTask {
            id: id.into(),
            name: id.into(),
            command: cmd.into(),
            description: String::new(),
            depends_on: deps.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn add_task_validates() {
        // Arrange
        let mut cfg = XtaskConfig::new();
        // Act & Assert
        assert!(cfg.add_task(task("a", "", &[])).is_err());
        cfg.add_task(task("a", "echo hi", &[])).unwrap();
        assert!(matches!(
            cfg.add_task(task("a", "echo dup", &[])),
            Err(TaskError::InvalidTask(_))
        ));
    }

    #[test]
    fn execution_order_respects_deps() {
        // Arrange
        let mut cfg = XtaskConfig::new();
        cfg.add_task(task("test", "true", &["build"])).unwrap();
        cfg.add_task(task("build", "true", &["fmt"])).unwrap();
        cfg.add_task(task("fmt", "true", &[])).unwrap();
        // Act
        let order = cfg.execution_order().unwrap();
        // Assert
        assert_eq!(order, vec!["fmt", "build", "test"]);
    }

    #[test]
    fn execution_order_detects_cycle() {
        // Arrange
        let mut cfg = XtaskConfig::new();
        cfg.add_task(task("a", "true", &["b"])).unwrap();
        cfg.add_task(task("b", "true", &["a"])).unwrap();
        // Act & Assert
        assert!(matches!(cfg.execution_order(), Err(TaskError::Cycle(_))));
    }

    #[test]
    fn execution_order_rejects_missing_dep() {
        // Arrange
        let mut cfg = XtaskConfig::new();
        cfg.add_task(task("a", "true", &["ghost"])).unwrap();
        // Act & Assert
        assert!(matches!(
            cfg.execution_order(),
            Err(TaskError::UnknownTask(_))
        ));
    }

    #[test]
    fn run_executes_command() {
        // Arrange
        let mut cfg = XtaskConfig::new();
        cfg.add_task(task("hello", "echo hello-xtask", &[]))
            .unwrap();
        // Act
        let res = cfg.run("hello").unwrap();
        // Assert
        assert!(res.success);
        assert!(res.stdout.contains("hello-xtask"));
    }

    #[test]
    fn run_reports_failure() {
        // Arrange
        let mut cfg = XtaskConfig::new();
        cfg.add_task(task("bad", "echo oops >&2; exit 3", &[]))
            .unwrap();
        // Act & Assert
        match cfg.run("bad") {
            Err(TaskError::Failed { code, stderr, .. }) => {
                assert_eq!(code, Some(3));
                assert!(stderr.contains("oops"));
            }
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    #[test]
    fn run_all_executes_in_order_and_stops_on_failure() {
        // Arrange: b writes a marker, c fails — a must run first
        let dir = std::env::temp_dir().join("sigmaos-xtask-runall");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("marker.txt");
        let mut cfg = XtaskConfig {
            tasks: BTreeMap::new(),
            workdir: Some(dir.clone()),
        };
        cfg.add_task(task("a", "echo ran > a.txt", &[])).unwrap();
        cfg.add_task(task(
            "b",
            &format!("echo b-ran > {}", marker.display()),
            &["a"],
        ))
        .unwrap();
        cfg.add_task(task("c", "exit 1", &["b"])).unwrap();
        cfg.add_task(task("d", "echo ran > d.txt", &["c"])).unwrap();
        // Act
        let res = cfg.run_all();
        // Assert: fails at c; a.txt and marker exist, d never ran
        assert!(res.is_err());
        assert!(dir.join("a.txt").exists());
        assert!(marker.exists());
        assert!(!dir.join("d.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_roundtrip_preserves_deps() {
        // Arrange
        let mut cfg = XtaskConfig::new();
        cfg.add_task(task("a", "true", &["b"])).unwrap();
        cfg.add_task(task("b", "true", &[])).unwrap();
        // Act
        let json = cfg.to_json().unwrap();
        let back = XtaskConfig::from_json(&json).unwrap();
        // Assert
        assert_eq!(back.execution_order().unwrap(), vec!["b", "a"]);
    }
}
