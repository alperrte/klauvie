//! Reads the documented subagent fields of a hook payload.
//!
//! Claude: every hook that fires inside a subagent carries `agent_id` and `agent_type`; `Stop`
//! carries `background_tasks`, the session's in-flight work, present "when the task registry is
//! reachable". Only an entry's `id`, `type`, `status`, `agent_type` and workflow `name` are read.
//! `description`, `command` and `session_crons[].prompt` can hold prompt text and are never read.

use klauvie_domain::{AgentId, AgentKind, AgentName, MAX_RUNNING_AGENTS, RunningAgent};
use serde_json::Value;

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
/// Crons never count: a scheduled wakeup is not work in progress. Shell, monitor and MCP tasks do
/// not count either: a dev server or log tail can run for hours after the turn is done.
pub(crate) fn background(tasks: Option<&Value>) -> Option<Vec<RunningAgent>> {
    let mut agents = Vec::new();
    for task in tasks?.as_array()? {
        let task = task.as_object()?;
        let kind = match task.get("type")?.as_str()? {
            "subagent" => AgentKind::Subagent,
            "workflow" => AgentKind::Workflow,
            "teammate" => AgentKind::Teammate,
            "cloud session" => AgentKind::CloudSession,
            _ => continue,
        };
        if task
            .get("status")
            .and_then(Value::as_str)
            .is_some_and(finished)
        {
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

/// The documentation lists the array as in-flight work and only shows `running`. A status that
/// plainly says the task is over is still respected, so a lingering entry cannot hold a session.
fn finished(status: &str) -> bool {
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
