// English catalog: the source of truth. Every key here must exist in tr.ts (the compiler and
// messages.test.ts enforce it). `{name}` is a placeholder; `{ one, other }` is a plural message
// chosen by `count`. Only text Klauvie writes lives here: provider-originated content (workspace
// names, session ids, paths) is shown as received and never translated.
import type { Message } from '../types';

export const en = {
  // ---- common
  'common.retry': 'Try again',
  'common.showMore': 'Show more',
  'common.details': 'Details',
  'common.unknown': 'Unknown',
  'common.none': 'None',
  'common.clearFilter': 'Clear filter',
  'common.demo': 'Demo',
  'common.closeMessage': 'Close message',
  'common.closePanel': 'Close panel',
  'common.selectEmpty': 'Nothing to choose from.',
  'common.selected': '{label} selected',
  'count.sessions': { one: '{count} session', other: '{count} sessions' },

  // ---- language selector (header)
  'language.label': 'Language',
  'language.system': 'System',

  // ---- shell
  'nav.main': 'Main navigation',
  'nav.sessions': 'Sessions',
  'nav.integrations': 'Integrations',
  'nav.waiting': {
    one: '{count} session is waiting for you',
    other: '{count} sessions are waiting for you',
  },
  'header.allProviders': 'All providers',
  'header.provider': 'Provider',
  'header.monitoring': 'Monitoring status: ',
  'app.loading': 'Loading sessions',
  'app.waitingAnnouncement': {
    one: '{count} session is waiting for you.',
    other: '{count} sessions are waiting for you.',
  },

  'chip.starting': 'Starting…',
  'chip.shuttingDown': 'Shutting down…',
  'chip.notMonitoring': 'Not monitoring',
  'chip.recordingStopped': 'Recording stopped',
  'chip.noEvents': "Can't receive events",
  'chip.reconnecting': 'Reconnecting',
  'chip.delayed': 'Delayed',
  'chip.limited': 'Limited monitoring',
  'chip.monitoring': 'Monitoring',

  // ---- system strip
  'strip.label': 'System status',
  'strip.more': {
    one: '{count} more system status',
    other: '{count} more system statuses',
  },
  'strip.dismiss': 'Dismiss this notice',
  'strip.goToIntegrations': 'Go to Integrations',
  'strip.startupFailed.title': "Klauvie couldn't start.",
  'strip.startupFailed.body':
    "Local data couldn't be opened. Your agents aren't affected; Klauvie just can't watch them right now.",
  'strip.ipcUnavailable.title': "The event receiver couldn't start.",
  'strip.ipcUnavailable.body':
    "Agent events can't be received in this run. What's below is the last known state.",
  'strip.storage.title': "New events can't be saved.",
  'strip.storage.body': "Your agents keep running; Klauvie just can't keep a record.",
  'strip.ipcRetrying.title': "Can't receive agent events.",
  'strip.ipcRetrying.body': 'Reconnecting (attempt {attempt})…',
  'strip.ipcDisconnected.title': "Can't receive agent events.",
  'strip.ipcDisconnected.body': "The event receiver isn't connected.",
  'strip.trust.title': "Connection approvals couldn't be read.",
  'strip.trust.body':
    "In this run, Klauvie acts as if no connection is approved. Your agents aren't affected.",
  'strip.pending.title': {
    one: 'You have {count} pending notification.',
    other: 'You have {count} pending notifications.',
  },
  'strip.load.title': "Dashboard data couldn't be loaded.",
  'strip.load.body': "Your agents aren't affected. You can try again.",
  'strip.stale.title': "The dashboard couldn't be refreshed.",
  'strip.stale.body': 'Showing the last view received.',

  // ---- session status
  'status.permission': 'Waiting for permission',
  'status.question': 'Waiting for your answer',
  'status.attention': 'Waiting for your attention',
  'status.review': 'Ready to review',
  'status.activity': 'Recent activity',
  'status.unknown': 'Status unknown',
  'status.ended': 'Session ended',
  'status.activityWith': 'Recent activity: {activity}',
  'status.srLastKnown': ', last known',
  'status.srUnread': ', has an unread notification',

  'activity.fileRead': 'File read',
  'activity.fileEdit': 'File edit',
  'activity.commandExecution': 'Command',
  'activity.search': 'Search',
  'activity.toolActivity': 'Tool use',
  'activity.other': 'Other activity',
  'activityInline.fileRead': 'a file read',
  'activityInline.fileEdit': 'a file edit',
  'activityInline.commandExecution': 'a command',
  'activityInline.search': 'a search',
  'activityInline.toolActivity': 'tool use',
  'activityInline.other': 'other activity',

  'sentence.permission': 'The agent is waiting for your permission to continue.',
  'sentence.question': 'The agent asked you a question and is waiting for your answer.',
  'sentence.attention': 'The agent is waiting for your attention.',
  'sentence.review':
    "The agent stopped; you can review the result. This doesn't mean the task finished successfully.",
  'sentence.activity':
    "Some activity was seen in this session most recently. It doesn't show that the agent is working right now.",
  'sentence.activityKnown':
    "The latest activity seen in this session was {activity}. It doesn't show that the agent is working right now.",
  'sentence.unknown':
    "Klauvie doesn't know this session's status. It updates when a supported event arrives.",
  'sentence.ended': 'This session ended. No new events are expected.',

  'lastKnown.permission': 'Before the restart: was waiting for permission',
  'lastKnown.question': 'Before the restart: was waiting for your answer',
  'lastKnown.attention': 'Before the restart: was waiting for your attention',
  'lastKnown.review': 'Before the restart: was ready to review',
  'lastKnown.activity': 'Before the restart: activity had been seen',

  'kind.permission': 'Permission request',
  'kind.question': 'Question',
  'kind.attention': 'Attention request',
  'kind.review': 'Ready to review',
  'kind.activity': 'Activity',
  'kind.unknown': 'Notification',
  'kind.ended': 'Notification',

  // ---- sections
  'section.all.label': 'All',
  'section.waiting.heading': 'Waiting for you',
  'section.waiting.label': 'Waiting for you',
  'section.waiting.short': 'Waiting',
  'section.review.heading': 'Ready to review',
  'section.review.label': 'Ready to review',
  'section.review.short': 'Review',
  'section.activity.heading': 'Activity seen',
  'section.activity.label': 'Activity',
  'section.activity.short': 'Activity',
  'section.lastKnown.heading': 'From the previous run · last known',
  'section.lastKnown.label': 'Last known',
  'section.lastKnown.short': 'Last known',
  'section.lastKnown.description':
    'Klauvie restarted. No new events have arrived from these sessions yet, so their states may have changed.',
  'section.other.heading': 'Other',
  'section.other.label': 'Other',
  'section.other.short': 'Other',

  // ---- time
  'time.agoSeconds': '{n}s ago',
  'time.agoMinutes': '{n}m ago',
  'time.agoHours': '{n}h ago',
  'time.yesterday': 'yesterday {time}',
  'time.dayAt': '{day}, {time}',
  'time.seconds': '{n}s',
  'time.minutes': '{n}m',
  'time.hours': '{n}h',
  'time.hoursMinutes': '{hours}h {minutes}m',
  'time.days': '{n}d',
  'time.inState': 'Time in this state · since {start}',
  'time.lastEventAgo': 'last event {when}',

  // ---- dashboard
  'dash.empty.title': 'No sessions yet.',
  'dash.empty.body':
    'Sessions will show up here once the first event arrives from Claude Code or Codex.',
  'dash.empty.action': 'Check integrations',
  'dash.filtered.title': 'No sessions match this filter.',
  'dash.waitingEmpty': 'Nothing is waiting for you.',
  'dash.waitingEmptyStale':
    'No new events yet in this run. Below are the states from before the restart.',
  'project.unknown': 'Unknown workspace',

  // ---- Vie's desk
  'desk.empty': 'The desk is clear. No unread notes.',
  'desk.greeting': 'Hey Boss! Shall we take a look at these?',
  'desk.notes': "Vie's notes: unread notifications",
  'desk.summaryWaiting': { one: '{count} session', other: '{count} sessions' },
  'desk.summaryWaitingRest': { one: 'is waiting for you', other: 'are waiting for you' },
  'desk.summaryReview': { one: '{count} session', other: '{count} sessions' },
  'desk.summaryReviewRest': { one: 'is ready to review', other: 'are ready to review' },
  'desk.more': { one: '+{count} more note', other: '+{count} more notes' },
  'desk.moreAtLeast': { one: 'At least {count} more note', other: 'At least {count} more notes' },
  'desk.noteLabel': '{summary}. {provider}. Open details',
  'vie.says.permission': 'Needs your OK. Your call.',
  'vie.says.question': 'Got a question for you.',
  'vie.says.attention': 'Could use your attention.',
  'vie.says.review': 'Stopped. Mind taking a look?',
  'vie.assurance': "I haven't touched anything.",

  // ---- notification content: the provider's own text is shown as received, never translated
  'content.questions.waiting': {
    one: 'Question waiting for your answer',
    other: '{count} questions waiting for your answer',
  },
  'content.questions.past': { one: 'Question it asked', other: '{count} questions it asked' },
  'content.questions.lastKnown': {
    one: 'Question asked before the restart',
    other: '{count} questions asked before the restart',
  },
  'content.permission.waiting': 'Permission it is waiting for',
  'content.permission.past': 'Permission it asked for',
  'content.permission.lastKnown': 'Permission asked for before the restart',
  'content.moreQuestions': { one: '+{count} more question', other: '+{count} more questions' },
  'content.options': 'Options',
  'content.multiSelect': 'More than one can be chosen',
  'content.singleSelect': 'One can be chosen',
  'content.truncated': 'Shortened. Klauvie keeps only a limited part of long content.',
  'content.readOnly': 'For reference only. Klauvie does not answer or approve anything.',
  'content.field.tool': 'Tool',
  'content.field.operation': 'Action',
  'content.field.program': 'Program',
  'content.field.target': 'File',
  'content.field.detail': 'Description',
  'content.operation.command': 'Run a command',
  'content.operation.fileEdit': 'Edit a file',
  'content.operation.fileRead': 'Read a file',
  'content.operation.search': 'Search files',
  'content.operation.other': 'Other action',

  // ---- session card
  'card.session': ' · session ',
  'card.unread': { one: 'unread note', other: '{count} unread notes' },
  'card.openFolder': 'Open folder: {title}',
  'card.options': 'Options for {title}',
  'menu.details': 'Details',
  'menu.notifications': "This session's notifications",
  'menu.technical': 'Technical details',
  'menu.copyId': 'Copy session ID',
  'toast.idCopied': 'Session ID copied',
  'toast.copyFailed': "Couldn't copy. Try again.",
  'toast.approved': 'Connection approved',
  'toast.revoked': 'Trust revoked',
  'surface.vsCodePanel': 'VS Code panel',
  'surface.cli': 'CLI',

  // ---- detail panel
  'drawer.status': 'Status',
  'drawer.freshQuestion': 'How current is this status?',
  'drawer.fresh.liveVerified.lead': 'Verified in this run.',
  'drawer.fresh.liveVerified.body':
    "The latest event arrived in this run and matched a verified rule. This doesn't guarantee the agent is working right now; it only says the latest event is reliable.",
  'drawer.fresh.lastKnown.lead': 'Last known.',
  'drawer.fresh.lastKnown.body':
    "This comes from the previous run, from the local record. No new event has arrived from this session since Klauvie restarted, so the agent's state may have changed. When a new, verified event arrives, the card moves to the live section.",
  'drawer.fresh.liveVerified.short': 'Verified in this run',
  'drawer.fresh.lastKnown.short': 'Last known · from the previous run',
  'drawer.time.waiting': '{duration} · since {start}',
  'drawer.time.since': 'Since {start}',
  'drawer.time.lastEvent': 'Last event {when}',
  'drawer.lastKnownBanner.lead': 'Last known',
  'drawer.lastKnownBanner.rest': ' · no new events since the restart.',
  'drawer.notes': "Vie's notes",
  'drawer.explainQuestion': 'What do Mark as read and Dismiss do?',
  'drawer.explainRead': 'Mark as read',
  'drawer.explainDismiss': 'Dismiss',
  'drawer.explainAnd': 'and',
  'drawer.explainRest':
    "only affect the notification; they don't change the agent's state. They are independent: marking as read doesn't dismiss, and dismissing doesn't mark as read. Opening the folder or this panel does neither.",
  'drawer.noOpen': 'No open notifications for this session.',
  'drawer.hint':
    "Mark as read: the note leaves the desk and stays in Notifications. Dismiss: closes the notification. Neither touches the agent's state.",
  'drawer.dismissed': 'Dismissed',
  'drawer.markRead': 'Mark as read',
  'drawer.read': 'Read',
  'drawer.dismiss': 'Dismiss',
  'drawer.noteUnread': 'unread',
  'drawer.noteRead': 'read {when}',
  'drawer.noteDismissed': 'dismissed {when}',
  'drawer.goToSession': 'Go to session',
  'drawer.goDisabled': 'Go to session stays off until it is verified.',
  'drawer.openFolder': 'Open folder',

  'tech.title': 'Technical details',
  'tech.hint': 'ID, path, evidence',
  'tech.sessionId': 'Session ID',
  'tech.workspace': 'Workspace',
  'tech.configurationId': 'Configuration ID',
  'tech.providerSource': 'Provider · source',
  'tech.surfaceDeclared':
    '{surface} (declared) · derived from the configuration; not a domain field',
  'tech.domainState': 'Domain state',
  'tech.times': 'Times',
  'tech.lastEvent': 'Last event {when}',
  'tech.stateChanged': 'state changed {when}',
  'tech.lastActivity': 'last activity {when}',
  'tech.reliability': 'Data reliability',

  // ---- integrations
  'integrations.loadFailed': "Integrations couldn't be read.",
  'integrations.trustLoadFailed.title': "Connection approvals couldn't be read.",
  'integrations.trustLoadFailed.body': 'In this run, Klauvie acts as if no connection is approved.',
  'integrations.lead':
    "Klauvie turns a configuration's events into status and notifications only if you approve it. This screen doesn't install, repair or change hook files.",
  'integrations.found': 'Configurations found',
  'integrations.foundNone': 'No Claude Code or Codex configuration was found on this computer.',
  'integrations.approvedHeading': 'Approved connections',
  'integrations.approvedNone': 'No approved connections yet.',
  'integrations.approved': 'Approved',
  'integrations.check': 'Check connection',
  'integrations.recheck': 'Check again',
  'integrations.scope.user': 'User settings',
  'integrations.scope.project': 'Project settings',

  'capability.stop': 'Ready to review (Stop)',
  'capability.claudeWrite': 'File edit activity (Write)',
  'capability.claudePermissionRequest': 'Permission requests',
  'capability.claudeAskUserQuestion': 'Questions',
  'capability.codexRequestUserInput': 'Codex questions',

  'integrations.health.notChecked.label': 'Not checked.',
  'integrations.health.notChecked.hint': 'Check the connection before approving.',
  'integrations.health.checking.label': 'Checking…',
  'integrations.health.checking.hint': 'Reading the hook settings and the latest panel event.',
  'integrations.health.configured.label': 'Hook is installed; no panel event verified yet.',
  'integrations.health.configured.hint':
    'Let a panel session with this configuration finish a turn, then check again.',
  'integrations.health.verified.label': 'Verified.',
  'integrations.health.verified.hint':
    "The hook reaches Klauvie in this configuration. This doesn't grant trust; you give the approval.",
  'integrations.health.needsRepair.label': 'Needs repair.',
  'integrations.health.needsRepair.hint':
    "The hook settings aren't in the expected shape. This screen doesn't change hook files.",
  'integrations.health.unknown.label': "The check couldn't finish.",
  'integrations.health.unknown.hint': 'Check again.',
  'integrations.health.disconnected.label': 'No Klauvie hook.',
  'integrations.health.disconnected.hint':
    'No hook that sends events to Klauvie was found in this configuration.',

  'integrations.validity.needsReapproval':
    'Invalid: the folder may have been moved or deleted. It needs approval again.',
  'integrations.validity.unreadable':
    "The record couldn't be read. Revoke trust and approve again.",

  'integrations.form.label': 'Approve connection',
  'integrations.form.surfaceLegend': 'Where do you use this configuration?',
  'integrations.form.eventsLegend':
    'Which events should Klauvie turn into status and notifications?',
  'integrations.form.noneVerified':
    "No verified event on this surface yet, so approval isn't possible.",
  'integrations.form.pendingLabel': 'Not verified yet',
  'integrations.form.pendingItem': 'not verified yet',
  'integrations.form.note':
    "Approval doesn't make an event verified; it only lets Klauvie use the events you select from this configuration. Hook files are not touched.",
  'integrations.form.approve': 'Approve',
  'integrations.form.update': 'Update approval',

  'integrations.codex.step1Done':
    "Step 1 done: the Codex hook reaches Klauvie. Step 2: give Klauvie's approval below. Without approval, events are only observed; no status or notifications are produced.",
  'integrations.codex.bothDone':
    "The hook reaches Klauvie and Klauvie's approval is given. If the hook command changes, Codex asks for trust again; that doesn't affect Klauvie's approval.",
  'integrations.codex.twoApprovals':
    'Codex asks for two separate approvals. 1) In the Codex Hooks screen, trust only the “Klauvie managed local hook” entries; if the hook command changes, Codex asks for trust again. 2) Then give Klauvie’s approval. Klauvie doesn’t grant or change Codex’s trust.',

  'integrations.record.surface': 'Surface',
  'integrations.record.declared': '{surface} (declared)',
  'integrations.record.selected': 'Selected events',
  'integrations.record.withdrawn': 'Inactive',
  'integrations.record.withdrawnBody': '{events}: the contract no longer allows them.',
  'integrations.record.approval': 'Approval',
  'integrations.record.approvedAt': '{when} · contract version {version}',
  'integrations.record.revokeGroup': 'Revoke trust',
  'integrations.record.revokeBody':
    "New events won't produce status or notifications. This configuration's sessions stay in their last known state; open notifications aren't deleted. Hook files are not touched.",
  'integrations.record.revoke': 'Revoke trust',
  'integrations.record.revokeAsk': 'Revoke trust…',
  'integrations.record.cancel': 'Cancel',

  // ---- errors (typed backend errors are mapped to these; the error kinds themselves never change)
  'error.busy': 'Klauvie is busy right now. Try again in a moment.',
  'error.timeout': 'No response in time. Try again.',
  'error.shuttingDown': 'Klauvie is closing.',
  'error.alreadyRunning': 'Klauvie is already open in another window.',
  'error.runtimeUnavailable': 'Monitoring is stopped right now. Choose Try again.',
  'error.invalidInput': 'This item is no longer valid. The list was refreshed.',
  'error.notFound': 'This item is no longer in the list. The list was refreshed.',
  'error.rateLimited': 'Wait a moment and try again.',
  'error.storage': "The local record couldn't be read or written.",
  'error.internal': 'Klauvie ran into an unexpected error. Try again.',
  'error.folder.noWorkspace': "This session's workspace is unknown.",
  'error.folder.invalid': "The workspace isn't a valid local folder.",
  'error.folder.networkLocation': "Network locations aren't opened, for security.",
  'error.folder.notFound': 'Folder not found. It may have been moved or deleted.',
  'error.folder.openFailed': "File Explorer couldn't be started. Try again.",
  'error.folder.unsupported': "Opening folders isn't supported on this system.",
  'error.trust.notApproved': 'Pick the events to approve first.',
  'error.trust.healthNotVerified': 'Check the connection first. Approval needs a verified check.',
  'error.trust.capabilityNotAllowed': "The selected event isn't allowed on this surface.",
  'error.trust.unsupportedDirectory': "This configuration folder isn't supported.",
  'error.trust.configurationNotFound': 'This configuration is no longer on this computer.',
} as const satisfies Record<string, Message>;
