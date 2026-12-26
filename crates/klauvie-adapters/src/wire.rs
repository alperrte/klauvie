use klauvie_domain::{
    AgentId, AgentKind, AgentName, AgentReport, AttentionContent, BackgroundTask, ConfigurationId,
    MAX_BACKGROUND_TASKS, MAX_RUNNING_AGENTS, Provider, RunningAgent, SessionId, TaskKind,
    TaskReport, TurnId, WorkspaceId,
    content::{
        ContentText, MAX_DETAIL_BYTES, MAX_HEADER_BYTES, MAX_LABEL_BYTES,
        MAX_OPTION_DESCRIPTION_BYTES, MAX_OPTIONS, MAX_PROGRAM_BYTES, MAX_QUESTION_BYTES,
        MAX_QUESTIONS, MAX_TARGET_BYTES, MAX_TOOL_BYTES, PermissionOperation, PermissionSummary,
        Question, QuestionOption, QuestionSet,
    },
};
use serde::{Deserialize, Serialize};

use crate::{
    HookEvent, HookKind, MAX_OBSERVATION_BYTES, ParseError, Tool, configuration_from_argument,
};

#[derive(Serialize)]
struct Observation<'a> {
    provider: Source,
    session_id: Option<&'a str>,
    workspace: Option<&'a str>,
    configuration: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    turn: Option<&'a str>,
    kind: HookKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<WireContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<WireAgent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<Vec<WireAgent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tasks: Option<WireTasks>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    asks_in_text: bool,
}

/// The wire form of a [`TaskReport`] that says something. A report that says nothing is left out,
/// which is also what a hook of an older Klauvie sends.
#[derive(Serialize, Deserialize)]
enum WireTasks {
    Unreadable,
    InFlight(Vec<WireTask>),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireTask {
    id: String,
    kind: WireTaskKind,
}

/// Agents travel in `background`, so [`TaskKind::Agent`] has no wire form.
#[derive(Clone, Copy, Serialize, Deserialize)]
enum WireTaskKind {
    Shell,
    Other,
}

impl WireTasks {
    fn new(report: &TaskReport) -> Option<Self> {
        match report {
            TaskReport::NotReported => None,
            TaskReport::Unreadable => Some(Self::Unreadable),
            TaskReport::InFlight(tasks) => Some(Self::InFlight(
                tasks
                    .iter()
                    .map(|task| WireTask {
                        id: task.id.as_str().to_owned(),
                        kind: match task.kind {
                            TaskKind::Shell => WireTaskKind::Shell,
                            TaskKind::Agent | TaskKind::Other => WireTaskKind::Other,
                        },
                    })
                    .collect(),
            )),
        }
    }

    fn validate(self) -> Result<TaskReport, ParseError> {
        let tasks = match self {
            Self::Unreadable => return Ok(TaskReport::Unreadable),
            Self::InFlight(tasks) if tasks.len() <= MAX_BACKGROUND_TASKS => tasks,
            Self::InFlight(_) => return Err(ParseError::InvalidPayload),
        };
        tasks
            .into_iter()
            .map(|task| {
                Ok(BackgroundTask {
                    id: AgentId::new(&task.id).ok_or(ParseError::InvalidPayload)?,
                    kind: match task.kind {
                        WireTaskKind::Shell => TaskKind::Shell,
                        WireTaskKind::Other => TaskKind::Other,
                    },
                })
            })
            .collect::<Result<_, _>>()
            .map(TaskReport::InFlight)
    }
}

/// The wire form of [`RunningAgent`]. Decoding validates every field again.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireAgent {
    id: String,
    kind: WireAgentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum WireAgentKind {
    Subagent,
    Workflow,
    Teammate,
    CloudSession,
}

impl From<&RunningAgent> for WireAgent {
    fn from(agent: &RunningAgent) -> Self {
        Self {
            id: agent.id.as_str().to_owned(),
            kind: match agent.kind {
                AgentKind::Subagent => WireAgentKind::Subagent,
                AgentKind::Workflow => WireAgentKind::Workflow,
                AgentKind::Teammate => WireAgentKind::Teammate,
                AgentKind::CloudSession => WireAgentKind::CloudSession,
            },
            name: agent.name.as_ref().map(|name| name.as_str().to_owned()),
        }
    }
}

impl WireAgent {
    fn validate(self) -> Result<RunningAgent, ParseError> {
        Ok(RunningAgent {
            id: AgentId::new(&self.id).ok_or(ParseError::InvalidPayload)?,
            kind: match self.kind {
                WireAgentKind::Subagent => AgentKind::Subagent,
                WireAgentKind::Workflow => AgentKind::Workflow,
                WireAgentKind::Teammate => AgentKind::Teammate,
                WireAgentKind::CloudSession => AgentKind::CloudSession,
            },
            name: self
                .name
                .map(|name| AgentName::new(&name).ok_or(ParseError::InvalidPayload))
                .transpose()?,
        })
    }
}

#[derive(Serialize, Deserialize)]
enum Source {
    Claude,
    Codex,
}

/// Encodes the observation within [`MAX_OBSERVATION_BYTES`]. Content that does not fit is
/// shortened step by step and left out last, so the event itself is always forwarded.
pub fn encode_observation(event: &HookEvent) -> Result<Vec<u8>, ParseError> {
    let mut observation = Observation {
        provider: match event.provider {
            Provider::Claude => Source::Claude,
            Provider::Codex => Source::Codex,
        },
        session_id: event.session_id.as_ref().map(SessionId::as_str),
        workspace: event.workspace.as_ref().map(WorkspaceId::as_str),
        configuration: event.configuration.as_ref().map(ConfigurationId::as_str),
        turn: event.turn.as_ref().map(TurnId::as_str),
        kind: event.kind,
        content: event.content.as_ref().map(WireContent::from),
        agent: event.agents.within.as_ref().map(WireAgent::from),
        background: event
            .agents
            .background
            .as_ref()
            .map(|agents| agents.iter().map(WireAgent::from).collect()),
        tasks: WireTasks::new(&event.agents.tasks),
        asks_in_text: event.asks_in_text,
    };
    loop {
        let bytes = serde_json::to_vec(&observation).map_err(|_| ParseError::InvalidPayload)?;
        if bytes.len() <= MAX_OBSERVATION_BYTES {
            return Ok(bytes);
        }
        match observation.content.take().and_then(WireContent::shorter) {
            Some(shorter) => observation.content = Some(shorter),
            // Without content the observation has the size it had before content existed.
            None => {
                return serde_json::to_vec(&observation).map_err(|_| ParseError::InvalidPayload);
            }
        }
    }
}

pub fn decode_observation(bytes: &[u8]) -> Result<HookEvent, ParseError> {
    if bytes.len() > crate::MAX_HOOK_BYTES {
        return Err(ParseError::Oversized);
    }
    if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(ParseError::InvalidPayload);
    }
    // Use owned strings when decoding to support escaped Windows paths.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Incoming {
        provider: Source,
        session_id: Option<String>,
        workspace: Option<String>,
        configuration: Option<String>,
        #[serde(default)]
        turn: Option<String>,
        kind: HookKind,
        /// Optional and validated on its own: content that fails validation is dropped and the
        /// notification falls back to its generic text.
        #[serde(default)]
        content: Option<serde_json::Value>,
        #[serde(default)]
        agent: Option<WireAgent>,
        #[serde(default)]
        background: Option<Vec<WireAgent>>,
        #[serde(default)]
        tasks: Option<WireTasks>,
        #[serde(default)]
        asks_in_text: bool,
    }
    let incoming: Incoming =
        serde_json::from_slice(bytes).map_err(|_| ParseError::InvalidPayload)?;
    let provider = match incoming.provider {
        Source::Claude => Provider::Claude,
        Source::Codex => Provider::Codex,
    };
    if !valid_kind(provider, incoming.kind) {
        return Err(ParseError::InvalidPayload);
    }
    let session_id = incoming
        .session_id
        .as_deref()
        .map(SessionId::new)
        .transpose()
        .map_err(|_| ParseError::InvalidPayload)?;
    let workspace = incoming
        .workspace
        .as_deref()
        .map(WorkspaceId::new)
        .transpose()
        .map_err(|_| ParseError::InvalidPayload)?;
    let turn = incoming
        .turn
        .as_deref()
        .map(TurnId::new)
        .transpose()
        .map_err(|_| ParseError::InvalidPayload)?;
    let content = incoming
        .content
        .and_then(|value| serde_json::from_value::<WireContent>(value).ok())
        .filter(|content| content.fits(provider, incoming.kind))
        .and_then(WireContent::validate);
    if incoming
        .background
        .as_ref()
        .is_some_and(|agents| agents.len() > MAX_RUNNING_AGENTS)
    {
        return Err(ParseError::InvalidPayload);
    }
    let agents = AgentReport {
        within: incoming.agent.map(WireAgent::validate).transpose()?,
        background: incoming
            .background
            .map(|agents| agents.into_iter().map(WireAgent::validate).collect())
            .transpose()?,
        tasks: incoming
            .tasks
            .map_or(Ok(TaskReport::NotReported), WireTasks::validate)?,
    };
    Ok(HookEvent {
        provider,
        session_id,
        turn,
        agents,
        asks_in_text: incoming.asks_in_text,
        workspace,
        content,
        configuration: incoming
            .configuration
            .as_deref()
            .map(|id| configuration_from_argument(id).ok_or(ParseError::InvalidPayload))
            .transpose()?,
        kind: incoming.kind,
    })
}

fn valid_kind(provider: Provider, kind: HookKind) -> bool {
    use crate::Tool;
    match (provider, kind) {
        (
            Provider::Codex,
            HookKind::PostToolUseFailure(_)
            | HookKind::Notification(_)
            | HookKind::Elicitation
            | HookKind::ElicitationResult
            | HookKind::StopFailure { .. },
        ) => false,
        (Provider::Codex, HookKind::PreToolUse(tool) | HookKind::PostToolUse(tool)) => {
            matches!(
                tool,
                Tool::Bash | Tool::ApplyPatch | Tool::RequestUserInput | Tool::Other
            )
        }
        (
            Provider::Claude,
            HookKind::PostModelRequest
            | HookKind::PreToolUse(Tool::ApplyPatch)
            | HookKind::PostToolUse(Tool::ApplyPatch)
            | HookKind::PostToolUseFailure(Tool::ApplyPatch),
        ) => false,
        (
            Provider::Claude,
            HookKind::PreToolUse(Tool::RequestUserInput)
            | HookKind::PostToolUse(Tool::RequestUserInput)
            | HookKind::PostToolUseFailure(Tool::RequestUserInput)
            | HookKind::PermissionRequest(Tool::RequestUserInput),
        ) => false,
        (Provider::Codex, HookKind::PermissionRequest(Tool::AskUserQuestion)) => false,
        _ => true,
    }
}

/// The wire form of [`AttentionContent`]. Decoding rebuilds it through the domain constructors,
/// so every string is cleaned and bounded again on the receiving side.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum WireContent {
    Questions {
        questions: Vec<WireQuestion>,
        truncated: bool,
    },
    Permission {
        tool: String,
        operation: WireOperation,
        target: Option<String>,
        program: Option<String>,
        detail: Option<String>,
        truncated: bool,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireQuestion {
    header: Option<String>,
    text: String,
    options: Vec<WireOption>,
    multi_select: Option<bool>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireOption {
    label: String,
    description: Option<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum WireOperation {
    Command,
    FileEdit,
    FileRead,
    Search,
    Other,
}

impl From<&AttentionContent> for WireContent {
    fn from(content: &AttentionContent) -> Self {
        let text = |text: &ContentText| text.as_str().to_owned();
        match content {
            AttentionContent::Questions(set) => Self::Questions {
                questions: set
                    .questions()
                    .iter()
                    .map(|question| WireQuestion {
                        header: question.header().map(text),
                        text: text(question.text()),
                        options: question
                            .options()
                            .iter()
                            .map(|option| WireOption {
                                label: text(&option.label),
                                description: option.description.as_ref().map(text),
                            })
                            .collect(),
                        multi_select: question.multi_select(),
                    })
                    .collect(),
                truncated: set.truncated(),
            },
            AttentionContent::Permission(summary) => Self::Permission {
                tool: text(&summary.tool),
                operation: match summary.operation {
                    PermissionOperation::Command => WireOperation::Command,
                    PermissionOperation::FileEdit => WireOperation::FileEdit,
                    PermissionOperation::FileRead => WireOperation::FileRead,
                    PermissionOperation::Search => WireOperation::Search,
                    PermissionOperation::Other => WireOperation::Other,
                },
                target: summary.target.as_ref().map(text),
                program: summary.program.as_ref().map(text),
                detail: summary.detail.as_ref().map(text),
                truncated: summary.truncated,
            },
        }
    }
}

impl WireContent {
    /// The next smaller form: without option descriptions, then without options, then only the
    /// first question. A permission loses its description. `None` when nothing is left to drop.
    fn shorter(self) -> Option<Self> {
        match self {
            Self::Questions { mut questions, .. } => {
                let descriptions = questions
                    .iter()
                    .flat_map(|question| &question.options)
                    .any(|option| option.description.is_some());
                let options = questions
                    .iter()
                    .any(|question| !question.options.is_empty());
                if descriptions {
                    questions
                        .iter_mut()
                        .flat_map(|question| &mut question.options)
                        .for_each(|option| option.description = None);
                } else if options {
                    questions
                        .iter_mut()
                        .for_each(|question| question.options.clear());
                } else if questions.len() > 1 {
                    questions.truncate(1);
                } else {
                    return None;
                }
                Some(Self::Questions {
                    questions,
                    truncated: true,
                })
            }
            Self::Permission {
                detail: Some(_),
                tool,
                operation,
                target,
                program,
                ..
            } => Some(Self::Permission {
                tool,
                operation,
                target,
                program,
                detail: None,
                truncated: true,
            }),
            Self::Permission { .. } => None,
        }
    }

    /// Questions belong to a question tool and a permission summary to a Claude permission
    /// request; Codex permission requests carry no content.
    fn fits(&self, provider: Provider, kind: HookKind) -> bool {
        match self {
            Self::Questions { .. } => matches!(
                (provider, kind),
                (
                    Provider::Claude,
                    HookKind::PreToolUse(Tool::AskUserQuestion)
                ) | (
                    Provider::Codex,
                    HookKind::PreToolUse(Tool::RequestUserInput)
                )
            ),
            Self::Permission { .. } => {
                provider == Provider::Claude
                    && matches!(kind, HookKind::PermissionRequest(tool) if tool != Tool::AskUserQuestion)
            }
        }
    }

    /// Rebuilds the content through the domain constructors. Anything that breaks a domain rule
    /// (too many entries, an empty required text, a name that is not an identifier) drops the
    /// whole content, so a damaged message never shows half-valid text.
    fn validate(self) -> Option<AttentionContent> {
        let mut short = false;
        let mut bounded = |raw: &str, max| {
            ContentText::bounded(raw, max).map(|(text, cut)| {
                short |= cut;
                text
            })
        };
        match self {
            Self::Questions {
                questions,
                truncated,
            } => {
                if questions.len() > MAX_QUESTIONS
                    || questions
                        .iter()
                        .any(|question| question.options.len() > MAX_OPTIONS)
                {
                    return None;
                }
                let mut items = Vec::with_capacity(questions.len());
                for question in questions {
                    let text = bounded(&question.text, MAX_QUESTION_BYTES)?;
                    let header = match question.header {
                        Some(header) => Some(bounded(&header, MAX_HEADER_BYTES)?),
                        None => None,
                    };
                    let mut options = Vec::with_capacity(question.options.len());
                    for option in question.options {
                        let label = bounded(&option.label, MAX_LABEL_BYTES)?;
                        let description = match option.description {
                            Some(text) => Some(bounded(&text, MAX_OPTION_DESCRIPTION_BYTES)?),
                            None => None,
                        };
                        options.push(QuestionOption { label, description });
                    }
                    items.push(Question::new(header, text, options, question.multi_select).0);
                }
                QuestionSet::new(items, truncated || short).map(AttentionContent::Questions)
            }
            Self::Permission {
                tool,
                operation,
                target,
                program,
                detail,
                truncated,
            } => {
                let target = match target {
                    Some(target) => Some(bounded(&target, MAX_TARGET_BYTES)?),
                    None => None,
                };
                let detail = match detail {
                    Some(detail) => Some(bounded(&detail, MAX_DETAIL_BYTES)?),
                    None => None,
                };
                let program = match program {
                    Some(program) => Some(ContentText::identifier(&program, MAX_PROGRAM_BYTES)?),
                    None => None,
                };
                Some(AttentionContent::Permission(PermissionSummary {
                    tool: ContentText::identifier(&tool, MAX_TOOL_BYTES)?,
                    operation: match operation {
                        WireOperation::Command => PermissionOperation::Command,
                        WireOperation::FileEdit => PermissionOperation::FileEdit,
                        WireOperation::FileRead => PermissionOperation::FileRead,
                        WireOperation::Search => PermissionOperation::Search,
                        WireOperation::Other => PermissionOperation::Other,
                    },
                    target,
                    program,
                    detail,
                    truncated: truncated || short,
                }))
            }
        }
    }
}
