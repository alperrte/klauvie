//! Reads the documented subagent and background-task fields of a hook payload.
//!
//! Claude: every hook that fires inside a subagent carries `agent_id` and `agent_type`; `Stop`
//! carries `background_tasks`, the session's in-flight work, present "when the task registry is
//! reachable". Only an entry's `id`, `type`, `status`, `agent_type` and workflow `name` are read.
//! `description`, `command` and `session_crons[].prompt` can hold prompt text and are never read.

use klauvie_domain::{
    AgentId, AgentKind, AgentName, BackgroundTask, MAX_BACKGROUND_TASKS, MAX_RUNNING_AGENTS,
    RunningAgent, TaskKind, TaskReport,
};
use serde_json::{Map, Value};

/// The agent the hook fired in, if the payload names one.
pub(crate) fn within(id: Option<&Value>, agent_type: Option<&Value>) -> Option<RunningAgent> {
    Some(RunningAgent {
        id: AgentId::new(id?.as_str()?)?,
        kind: AgentKind::Subagent,
        name: agent_type.and_then(Value::as_str).and_then(AgentName::new),
    })
}

/// The agent work still in flight, or `None` when the payload did not report it readably.
///
/// A missing array, or one with an entry Klauvie cannot read, means coverage is unknown. That is
/// reported as `None` so the caller keeps its old behaviour instead of trusting a partial list.
/// Crons never count: a scheduled wakeup is not work in progress. Shells, monitors and MCP tasks are
/// not agents; [`tasks`] reads them.
pub(crate) fn background(tasks: Option<&Value>) -> Option<Vec<RunningAgent>> {
    let mut agents = Vec::new();
    for task in tasks?.as_array()? {
        let task = task.as_object()?;
        let Some(kind) = agent_kind(task.get("type")?.as_str()?) else {
            continue;
        };
        if is_finished(task) {
            continue;
        }
        let id = AgentId::new(task.get("id")?.as_str()?)?;
        if agents.iter().any(|agent: &RunningAgent| agent.id == id) {
            continue;
        }
        let name = match kind {
            AgentKind::Subagent => task.get("agent_type"),
            AgentKind::Workflow => task.get("name"),
            AgentKind::Teammate | AgentKind::CloudSession => None,
        }
        .and_then(Value::as_str)
        .and_then(AgentName::new);
        if agents.len() < MAX_RUNNING_AGENTS {
            agents.push(RunningAgent { id, kind, name });
        }
    }
    Some(agents)
}

/// The background work of a `Stop` that is not an agent.
///
/// An entry Klauvie cannot read makes the whole list unreadable: it could be the build the session
/// waits for. A kind Klauvie does not know counts as work for the same reason.
pub(crate) fn tasks(tasks: Option<&Value>) -> TaskReport {
    match tasks {
        None => TaskReport::NotReported,
        Some(tasks) => in_flight(tasks).map_or(TaskReport::Unreadable, TaskReport::InFlight),
    }
}

fn in_flight(tasks: &Value) -> Option<Vec<BackgroundTask>> {
    let mut found: Vec<BackgroundTask> = Vec::new();
    for task in tasks.as_array()? {
        let task = task.as_object()?;
        let label = task.get("type")?.as_str()?;
        if agent_kind(label).is_some() || is_housekeeping(label) || is_finished(task) {
            continue;
        }
        let id = AgentId::new(task.get("id")?.as_str()?)?;
        if found.iter().any(|known| known.id == id) {
            continue;
        }
        let kind = match label {
            "shell" => TaskKind::Shell,
            _ => TaskKind::Other,
        };
        found.push(BackgroundTask { id, kind });
    }
    (found.len() <= MAX_BACKGROUND_TASKS).then_some(found)
}

fn agent_kind(label: &str) -> Option<AgentKind> {
    match label {
        "subagent" => Some(AgentKind::Subagent),
        "workflow" => Some(AgentKind::Workflow),
        "teammate" => Some(AgentKind::Teammate),
        "cloud session" => Some(AgentKind::CloudSession),
        _ => None,
    }
}

/// Claude Code's own upkeep. The user did not ask for it, so no answer waits for it.
fn is_housekeeping(label: &str) -> bool {
    matches!(label, "dream" | "memory save" | "auto-mode scan")
}

/// The documentation lists the array as in-flight work and only shows `running`. A status that
/// plainly says the task is over is still respected, so a lingering entry cannot hold a session.
fn is_finished(task: &Map<String, Value>) -> bool {
    task.get("status")
        .and_then(Value::as_str)
        .is_some_and(|status| {
            matches!(
                status.to_ascii_lowercase().as_str(),
                "completed"
                    | "complete"
                    | "done"
                    | "failed"
                    | "killed"
                    | "cancelled"
                    | "canceled"
                    | "stopped"
                    | "error"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_agent_work_and_ignores_shells_monitors_and_mcp_tasks() {
        let tasks = json!([
            {"id": "a1", "type": "subagent", "status": "running", "agent_type": "Explore",
             "description": "secret prompt text"},
            {"id": "s1", "type": "shell", "status": "running", "command": "npm run dev"},
            {"id": "m1", "type": "monitor", "status": "running"},
            {"id": "t1", "type": "MCP task", "status": "running"},
            {"id": "w1", "type": "workflow", "status": "running", "name": "release-check"},
            {"id": "c1", "type": "cloud session", "status": "running"}
        ]);
        let agents = background(Some(&tasks)).unwrap();
        let ids: Vec<_> = agents.iter().map(|agent| agent.id.as_str()).collect();
        assert_eq!(ids, ["a1", "w1", "c1"]);
        assert_eq!(agents[0].name.as_ref().unwrap().as_str(), "Explore");
        assert_eq!(agents[1].name.as_ref().unwrap().as_str(), "release-check");
        assert_eq!(agents[2].name, None);
    }

    #[test]
    fn an_empty_array_is_a_verified_nothing_in_flight() {
        assert_eq!(background(Some(&json!([]))), Some(Vec::new()));
    }

    #[test]
    fn missing_or_unreadable_arrays_mean_unknown_coverage() {
        assert_eq!(background(None), None);
        assert_eq!(background(Some(&json!("x"))), None);
        assert_eq!(background(Some(&json!([1]))), None);
        assert_eq!(
            background(Some(&json!([{"type": "subagent", "status": "running"}]))),
            None
        );
    }

    #[test]
    fn finished_and_duplicate_entries_do_not_count() {
        let tasks = json!([
            {"id": "a1", "type": "subagent", "status": "completed"},
            {"id": "a2", "type": "subagent", "status": "running"},
            {"id": "a2", "type": "subagent", "status": "running"}
        ]);
        let agents = background(Some(&tasks)).unwrap();
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].id.as_str(), "a2");
    }

    #[test]
    fn keeps_at_most_the_bounded_number_of_agents() {
        let tasks: Vec<_> = (0..20)
            .map(|i| json!({"id": format!("a{i}"), "type": "subagent", "status": "running"}))
            .collect();
        let agents = background(Some(&Value::Array(tasks))).unwrap();
        assert_eq!(agents.len(), MAX_RUNNING_AGENTS);
    }

    fn ids(report: TaskReport) -> Vec<(String, TaskKind)> {
        let TaskReport::InFlight(tasks) = report else {
            panic!("the list is readable");
        };
        tasks
            .into_iter()
            .map(|task| (task.id.as_str().to_owned(), task.kind))
            .collect()
    }

    #[test]
    fn reads_shells_monitors_and_unknown_kinds_as_background_work() {
        let list = json!([
            {"id": "a1", "type": "subagent", "status": "running"},
            {"id": "s1", "type": "shell", "status": "running", "command": "npm test"},
            {"id": "s1", "type": "shell", "status": "running", "command": "npm test"},
            {"id": "s2", "type": "shell", "status": "completed"},
            {"id": "m1", "type": "monitor", "status": "running"},
            {"id": "t1", "type": "MCP task", "status": "running"},
            {"id": "n1", "type": "something new", "status": "running"},
            {"id": "d1", "type": "memory save", "status": "running"}
        ]);
        let expected = [
            ("s1", TaskKind::Shell),
            ("m1", TaskKind::Other),
            ("t1", TaskKind::Other),
            ("n1", TaskKind::Other),
        ]
        .map(|(id, kind)| (id.to_owned(), kind));
        assert_eq!(ids(tasks(Some(&list))), expected);
        assert!(ids(tasks(Some(&json!([])))).is_empty());
    }

    #[test]
    fn a_task_list_that_cannot_be_read_fully_is_never_nothing_in_flight() {
        assert_eq!(tasks(None), TaskReport::NotReported);
        let too_many: Vec<_> = (0..=MAX_BACKGROUND_TASKS)
            .map(|i| json!({"id": format!("s{i}"), "type": "shell", "status": "running"}))
            .collect();
        for list in [
            json!("x"),
            json!([1]),
            json!([{"id": "s1", "status": "running"}]),
            json!([{"type": "shell", "status": "running"}]),
            json!([{"id": "bad\nid", "type": "shell", "status": "running"}]),
            Value::Array(too_many),
        ] {
            assert_eq!(tasks(Some(&list)), TaskReport::Unreadable, "{list}");
        }
    }

    #[test]
    fn origin_needs_a_valid_id_and_drops_unsafe_names() {
        let agent = within(Some(&json!("agent-1")), Some(&json!("code-reviewer"))).unwrap();
        assert_eq!(agent.name.unwrap().as_str(), "code-reviewer");
        let agent = within(Some(&json!("agent-1")), Some(&json!("bad\nname"))).unwrap();
        assert_eq!(agent.name, None);
        assert_eq!(within(None, Some(&json!("Explore"))), None);
        assert_eq!(within(Some(&json!(42)), None), None);
    }
}
