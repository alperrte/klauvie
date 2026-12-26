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
  'common.experimental': 'Experimental',
  'common.closeMessage': 'Close message',
  'common.closePanel': 'Close panel',
  'common.selectEmpty': 'Nothing to choose from.',
  'common.selected': '{label} selected',
  'common.cancel': 'Cancel',
  'common.close': 'Close',
  'common.copy': 'Copy',
  'common.copied': 'Copied.',
  'common.copyFailed': "Couldn't copy. Select the text and copy it yourself.",
  'count.sessions': { one: '{count} session', other: '{count} sessions' },

  // ---- first setup
  'onboarding.label': 'First setup',
  'onboarding.progress': 'Step {current} of {total}',
  'onboarding.skipAll': 'Skip setup',
  'onboarding.skipStep': 'Skip for now',
  'onboarding.back': 'Back',
  'onboarding.next': 'Continue',
  'onboarding.failed': "This step couldn't be saved. Try again.",
  // One sentence, said around Vie: the first half on the left, the second on the right.
  'onboarding.welcome.hello': 'Hi,',
  'onboarding.welcome.name': "I'm Vie.",
  'onboarding.welcome.body':
    "While Claude Code and Codex work, I keep an eye on them. I'll let you know when they ask you something or have work ready to review.",
  'onboarding.welcome.start': "Let's go",
  'onboarding.welcome.trust': 'No account needed. Your data stays on this computer.',
  // The brand's official slogan: English in every language (BRAND_IDENTITY §1).
  'onboarding.welcome.slogan': 'Your little coding buddy.',
  'onboarding.preferences.title': "Let's get to know each other",
  'onboarding.preferences.greeting': 'Nice to meet you, {nickname}!',
  'onboarding.rescan': 'Scan again',
  'onboarding.providers.title': "Let's look around your setup",
  'onboarding.providers.body':
    'Pick the tools Klauvie should watch. Being installed is not the same as being connected to Klauvie.',
  'onboarding.providers.choice': 'Tools to watch',
  'onboarding.providers.scanning': 'Let me take a look…',
  'onboarding.providers.foundBoth': "They're both here!",
  'onboarding.providers.foundOne': '{provider} is here!',
  'onboarding.providers.foundNone': "I couldn't find either yet. You can still pick one, or skip.",
  'onboarding.providers.unsure': "I couldn't look everywhere. Pick the ones you use.",
  'onboarding.providers.unchanged': 'I looked again. Nothing has changed.',
  'onboarding.providers.failed': "I couldn't look around. You can still pick the ones you use.",
  'onboarding.providers.program': 'Program',
  'onboarding.providers.extension': 'VS Code extension',
  'onboarding.providers.hook': 'Klauvie hook',
  'onboarding.finding.waiting': 'Looking…',
  'onboarding.finding.found': 'Found',
  'onboarding.finding.notFound': 'Not found',
  'onboarding.finding.undetermined': "Couldn't tell",
  'onboarding.finding.current': 'Installed',
  'onboarding.finding.outdated': 'Old version',
  'onboarding.finding.missing': 'Not installed',
  'onboarding.finding.installed': 'Added',
  'onboarding.finding.absent': 'Not added',
  'onboarding.finding.broken': 'Needs repair',
  'onboarding.finding.unreadable': "Couldn't read",

  'onboarding.noProviders.title': "You haven't picked a tool yet",
  'onboarding.noProviders.body':
    'This step depends on the tools you want Klauvie to watch. You can also pick them later.',
  'onboarding.noProviders.choose': 'Pick tools',
  'onboarding.connections.title': "Let's get the connections ready",
  'onboarding.connections.body':
    "Klauvie hears from your tools through a hook. That's a small entry in the tool's own settings that lets Klauvie know when something happens.",
  'onboarding.connections.waiting': "Pick a tool first, then I'll check what it needs.",
  'onboarding.connections.missingCount': {
    one: "{count} thing is missing. There's no rush.",
    other: "{count} things are missing. There's no rush.",
  },
  'onboarding.connections.unsure': "I couldn't check everything. We can look again.",
  'onboarding.connections.allReady': 'Everything is in its place!',
  'onboarding.connections.failed': "I couldn't check this time. Want to scan again?",
  'onboarding.connections.group.ready': 'In place',
  'onboarding.connections.group.missing': 'Missing',
  'onboarding.connections.group.unknown': "Couldn't be checked",
  'bridge.optional': 'Optional',
  'onboarding.connections.detail': 'Technical details',
  'onboarding.connections.hookName': '{provider} hook',
  'onboarding.connections.hook.installed':
    'Added to the settings. The first real activity will show whether it works.',
  'onboarding.connections.hook.absent':
    "Not added yet. Without it, Klauvie can't hear from {provider}.",
  'onboarding.connections.hook.broken':
    'Needs repair. Until then, some news may not reach Klauvie.',
  'onboarding.connections.hook.unreadable':
    "{provider}'s settings couldn't be read, so it's not clear whether the hook is there.",
  'onboarding.connections.hook.noProgram':
    "{provider} wasn't found on this computer. The hook can be added once it's installed.",
  'onboarding.connections.hook.noSettings':
    "{provider} hasn't created its settings yet. Open it once, then scan again.",
  'onboarding.connections.hookDetail.claude':
    "Adding the hook only changes Claude Code's settings.json file, or settings.local.json for a single project. If the file already exists, a backup is kept in the same folder. Your other settings and hooks stay as they are.",
  'onboarding.connections.hookDetail.codex':
    "Adding the hook only changes Codex's hooks.json file. If the file already exists, a backup is kept in the same folder. Your other settings and hooks stay as they are.",
  'bridge.state.current': 'Installed. “Go to session” can open the right VS Code window.',
  'bridge.state.connected': 'Installed, and an open VS Code window is talking to Klauvie.',
  'bridge.state.waiting':
    'Installed. It connects once you open VS Code, or reload a window that is already open.',
  'bridge.state.updated': 'Updated. Open VS Code windows use the new version after a reload.',
  'bridge.state.noEditor':
    "VS Code's own folder wasn't found, so the extension can't be added from here. Klauvie can watch without it.",
  'bridge.state.missing':
    'A VS Code extension. “Go to session” uses it to open the right window. Klauvie can watch without it.',
  'bridge.state.outdated': 'An old version is installed. “Go to session” may not work as expected.',
  'bridge.state.undetermined':
    "The VS Code extensions couldn't be checked. Klauvie can watch without the Bridge.",
  'bridge.detail':
    'Klauvie Bridge is installed from this computer as a local VS Code extension. It finds the window a session belongs to and reads the chat titles there.',
  'bridge.reloadDetail':
    'To reload a VS Code window, press Ctrl+Shift+P there, type “Reload Window” and press Enter. Let running work finish first, because a reload can interrupt it.',
  'onboarding.connections.asksFirst': 'No file changes until you confirm it.',
  'onboarding.connections.later': 'You can also add hooks later in Settings, under Integrations.',
  'onboarding.approval.title': 'Permissions are up to you',
  'onboarding.approval.body':
    'Your tools are your space, so you decide what I can hear. Nothing is approved until you choose it.',
  'onboarding.approval.provider.title': "Provider's approval",
  'onboarding.approval.provider.claude': 'Asks for no separate approval for the Klauvie hook.',
  'onboarding.approval.provider.codex':
    'In the Hooks screen, trust only hooks that run klauvie-hook.exe from Klauvie’s folder and nothing else. The name is no proof. If unsure, don’t trust it.',
  'onboarding.approval.provider.yours': "Only you can give this approval. Klauvie can't.",
  'onboarding.approval.activity.title': 'First real activity',
  'onboarding.approval.activity.body':
    "Use your tool as usual. That's when Klauvie verifies the connection.",
  'onboarding.approval.klauvie.title': "Klauvie's approval",
  'onboarding.approval.klauvie.body':
    'Once the connection is verified, you choose which events Klauvie watches.',
  'onboarding.approve.action': 'Choose events for {provider}…',
  'integrations.form.title': "Klauvie's approval for {provider}",
  'onboarding.watch.action': 'What can be watched?',
  'onboarding.watch.title': 'What can Klauvie watch?',
  'onboarding.watch.where':
    "In VS Code panel sessions, and only what you choose. Terminal sessions aren't supported yet.",
  'onboarding.watch.unknown':
    'Klauvie found no settings folder for this tool. Once it does, the events are listed here.',
  'onboarding.watch.limits.claude':
    'Usage limits start turned off. After your approval you can turn them on in Settings, under Integrations.',
  'onboarding.watch.limits.codex': 'Plan limits are read from Codex itself after your approval.',
  'onboarding.watch.gaps.codex':
    "Permission requests can't be watched yet. News that a subagent has finished may sometimes be missing.",
  'onboarding.verification.title': "Let's check your connections",
  'onboarding.verification.body':
    'A connected tool can reach Klauvie, and your approval is valid. Verified live means real activity has arrived since Klauvie was opened.',
  'onboarding.verification.live': 'Verified live since opening',
  'onboarding.verification.notLive': 'No activity since opening yet',
  'onboarding.verification.review': '{provider} may ask you to trust the hook first.',
  'onboarding.verification.next.notInstalled':
    "{provider}'s settings don't have the Klauvie hook. You can add it in Settings, under Integrations.",
  'onboarding.verification.next.undetermined':
    "It isn't known yet whether this connection works. Check again.",
  'onboarding.verification.next.checking': 'Checking the connection. It takes a few seconds.',
  'onboarding.verification.next.waitingForActivity':
    'The hook is in place. Use {provider} as usual. The first real activity verifies the connection.',
  'onboarding.verification.next.approvalNeeded':
    '{provider} reaches Klauvie. Your approval is next: choose which events to watch.',
  'onboarding.verification.next.approvalLater':
    'Your approval needs renewing. Use {provider} as usual first. After the first real activity you can choose here.',
  'onboarding.verification.next.connected':
    'The events you approved are watched in {provider} sessions.',
  'onboarding.verification.next.problem':
    "Klauvie can't hear from {provider} right now. You can repair it in Settings, under Integrations.",
  'onboarding.test.summary': "Don't want to wait?",
  'onboarding.test.how':
    "Paste this message into your tool's chat and send it yourself. Klauvie sends no messages.",
  'onboarding.test.message':
    "This is a connection test. Don't read files or run commands. Just reply “OK”.",
  'onboarding.test.copy': 'Copy message',
  'onboarding.test.cost':
    "It uses a little of your plan. You don't have to try it: your everyday work verifies the connection too, and later is fine.",
  'onboarding.verification.note.live': 'I hear you loud and clear!',
  'onboarding.verification.note.connected': "We're connected. I'm waiting for the first activity.",
  'onboarding.verification.note.almost': 'Nearly there. No rush.',
  'onboarding.verification.note.missing': "I can't hear anything yet. We can connect later, too.",
  'onboarding.verification.note.problem': 'The line is broken somewhere.',
  'onboarding.verification.note.unsure': "I'm not sure. Shall we look again?",
  'onboarding.verification.note.failed': "I couldn't check this time. Shall we try again?",
  'onboarding.celebration.ready.start': "We're ready to",
  'onboarding.celebration.ready.end': 'work together, {nickname}!',
  'onboarding.celebration.almost.start': "We're almost",
  'onboarding.celebration.almost.end': 'ready, {nickname}.',
  'onboarding.celebration.tools': 'Your tools',
  'onboarding.celebration.noTools': 'No tool picked',
  'onboarding.celebration.activity': 'Vie: {activity}',
  'onboarding.celebration.voiceOn': 'Voice lines on',
  'onboarding.celebration.voiceOff': 'Voice lines off',
  'onboarding.celebration.lead.live':
    "The connection is live. I'll let you know when something happens.",
  'onboarding.celebration.lead.liveSome':
    "One is live, the other isn't connected yet. You can finish it in Settings, under Integrations.",
  'onboarding.celebration.lead.connected':
    "The connection is set up. The first real activity will show that it's live.",
  'onboarding.celebration.lead.connectedSome':
    "One is connected, the other isn't yet. You can finish it in Settings, under Integrations.",
  'onboarding.celebration.lead.none':
    "No connection works yet, so I can't let you know about anything for now. You can finish it in Settings, under Integrations.",
  'onboarding.celebration.lead.noTools':
    "You haven't picked a tool, so I can't let you know about anything for now. You can connect one in Settings, under Integrations.",
  'onboarding.celebration.lead.unreadable':
    "I couldn't read the state of your connections. You can look again in Settings, under Integrations.",
  'onboarding.celebration.open': 'Open Klauvie',
  'onboarding.celebration.later': 'You can change everything about Vie later in Settings.',

  // ---- language selector (header)
  'language.label': 'Language',
  'language.system': 'System',

  // ---- shell
  'nav.main': 'Main navigation',
  'nav.sessions': 'Sessions',
  'nav.history': 'Session history',
  'nav.notifications': 'Notifications',
  'nav.settings': 'Settings',
  'nav.unread': {
    one: '{count} unread notification',
    other: '{count} unread notifications',
  },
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
  'strip.update.title': 'Klauvie {version} is out.',
  'strip.update.show': 'See the update',
  'strip.load.title': "Dashboard data couldn't be loaded.",
  'strip.load.body': "Your agents aren't affected. You can try again.",
  'strip.stale.title': "The dashboard couldn't be refreshed.",
  'strip.stale.body': 'Showing the last view received.',

  // ---- session status
  'status.permission': 'Waiting for permission',
  'status.question': 'Waiting for your answer',
  'status.attention': 'Waiting for your attention',
  'status.review': 'Ready to review',
  'status.agents': 'Subagents running',
  'status.tasks': 'Background work running',
  'status.activity': 'Recent activity',
  'status.stopped': 'Stopped',
  'status.quiet': 'No recent signal',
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
  'sentence.questionBackground':
    'The agent asked you a question. Work it started in the background is still running.',
  'sentence.attention': 'The agent is waiting for your attention.',
  'sentence.review':
    "The agent stopped; you can review the result. This doesn't mean the task finished successfully.",
  'sentence.agents':
    "The main reply paused, but its subagents are still running. It isn't ready to review yet.",
  'sentence.tasks':
    "The main reply paused, but work it started in the background is still running. It isn't ready to review yet.",
  'sentence.activity':
    "Some activity was seen in this session most recently. It doesn't show that the agent is working right now.",
  'sentence.activityKnown':
    "The latest activity seen in this session was {activity}. It doesn't show that the agent is working right now.",
  'sentence.stopped':
    'This turn was interrupted before it finished. Any question or permission request it had open is closed.',
  'sentence.stoppedAgents':
    'This turn was interrupted before it finished. Klauvie got no report that its subagents finished.',
  'sentence.quiet':
    "No event has arrived for at least 30 minutes. That doesn't mean the task finished; the status updates with the next event.",
  'sentence.quietAgents':
    "Subagents were reported running, but no event has arrived for at least 30 minutes. Klauvie can't tell whether they finished.",
  'sentence.unknown':
    "Klauvie doesn't know this session's status. It updates when a supported event arrives.",
  'sentence.ended': 'This session ended. No new events are expected.',

  'lastKnown.permission': 'Before the restart: was waiting for permission',
  'lastKnown.question': 'Before the restart: was waiting for your answer',
  'lastKnown.attention': 'Before the restart: was waiting for your attention',
  'lastKnown.review': 'Before the restart: was ready to review',
  'lastKnown.activity': 'Before the restart: activity had been seen',
  'lastKnown.agents': 'Before the restart: subagents were running',
  'lastKnown.tasks': 'Before the restart: background work was running',

  'lastKnown.stopped': 'Before the restart: had been stopped',

  'kind.permission': 'Permission request',
  'kind.question': 'Question',
  'kind.attention': 'Attention request',
  'kind.review': 'Ready to review',
  'kind.activity': 'Activity',
  'kind.agents': 'Subagents',
  'kind.tasks': 'Background work',
  'kind.stopped': 'Notification',
  'kind.quiet': 'Notification',
  'kind.unknown': 'Notification',
  'kind.ended': 'Notification',

  // ---- running agents (subagents and other background agents of a session)
  'agents.count': { one: '{count} subagent running', other: '{count} subagents running' },
  'agents.listLabel': 'Running subagents',
  'agents.lastListLabel': 'Last reported subagents',
  'agents.toggle': { one: '{count} subagent', other: '{count} subagents' },
  'agents.kind.subagent': 'Subagent',
  'agents.kind.workflow': 'Workflow',
  'agents.kind.teammate': 'Teammate',
  'agents.kind.cloudSession': 'Cloud session',

  // ---- sections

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
  'time.daysHours': '{days}d {hours}h',
  'time.inState': 'Time in this state · since {start}',
  'time.lastEventAgo': 'last event {when}',

  // ---- dashboard
  'dash.empty.title': 'No sessions yet.',
  'dash.empty.body':
    'Sessions will show up here once the first event arrives from Claude Code or Codex.',
  'dash.empty.action': 'Check integrations',
  'dash.filtered.title': 'No sessions match this filter.',
  'dash.current.heading': 'Open sessions',
  'dash.groupsLabel': 'Sessions by project',
  'dash.idle.title': 'No open sessions right now.',
  'dash.idle.body':
    'A Claude Code or Codex session shows up here as soon as it sends its first event. Finished sessions move to Session history.',
  'dash.idle.action': 'Open session history',
  'dash.lastKnown.heading': 'Last seen',
  'dash.lastKnown.description':
    'Klauvie restarted. No new events have arrived from these sessions yet, so their states may have changed.',
  // ---- plan limits
  'limits.label': 'Plan limits',
  'limits.provider': '{provider} limits',
  'limits.account': 'Account {n}',
  'limits.period.week': 'Weekly',
  'limits.period.days': '{n}-day',
  'limits.period.hours': '{n}-hour',
  'limits.period.minutes': '{n}-minute',
  'limits.left': '{percent} left',
  'limits.sentence': '{period} limit: {left} left',
  'limits.resets': 'Resets in {time}',
  'limits.resetsAt': 'Resets on {date}',
  'limits.ended': 'Period over, waiting for the new value',
  'limits.readAt': 'Read {when}',
  'limits.lastKnown': 'Last known, {when}',
  'limits.gap.waiting': 'No values yet. Klauvie reads them after {provider} activity.',
  'limits.gap.waitingTerminal':
    'No values yet. Klauvie only gets them from terminal sessions right now.',
  'limits.gap.notConnected': "Klauvie isn't reading your {provider} limits yet.",
  'limits.gap.notApproved': "This connection isn't approved in Klauvie yet.",
  'limits.gap.notInstalled': "The {provider} program wasn't found on this computer.",
  'limits.gap.noPlan': '{provider} is signed in with an account that has no plan limits.',
  'limits.gap.failed': "The last reading didn't work. Klauvie will try again after new activity.",
  'limits.openIntegrations': 'Open integrations',
  'limits.notice.warning': '{provider} limit is running low',
  'limits.notice.reached': '{provider} limit is used up',
  'limits.notice.renewed': '{provider} limit has reset',
  'limits.toast': '{title}. {detail}',
  'project.namesake': '{name} ({number})',
  'project.unknown': 'Unknown workspace',

  // ---- session history
  'history.description':
    'Finished sessions and earlier sessions whose state was never known. Deleting here is permanent; open sessions are never deleted.',
  'history.search.label': 'Search session history',
  'history.search.placeholder': 'Search projects and sessions',
  'history.search.clear': 'Clear search',
  'history.noMatch': 'No sessions match your search.',
  'history.empty.title': 'No sessions in history.',
  'history.empty.body':
    'Finished sessions are kept here until they are deleted or reach the retention limit.',
  'history.clearAll': 'Clear history',
  'history.confirmAll.title': 'Clear the whole history?',
  'history.confirmAll.body':
    'Every finished session and its notifications will be deleted from this computer. Open sessions stay. This can’t be undone.',
  'history.confirmOne.title': 'Delete {name}?',
  'history.confirmOne.body':
    'This session and its notifications will be deleted from this computer. This can’t be undone.',
  'history.confirmOne.action': 'Delete',
  'history.toast.deleted': { one: 'Deleted {count} session.', other: 'Deleted {count} sessions.' },
  'history.toast.kept': 'Nothing was deleted: this session is still being watched.',
  'history.toast.nothing': 'There are no finished sessions to delete.',
  'history.toast.partial': 'Some sessions are still there. Try again in a moment.',

  // ---- Vie's desk
  'desk.empty': 'The desk is clear. No unread notes.',
  'desk.greeting': 'Hey {nickname}! Shall we take a look at these?',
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
  'card.meta': '{provider} · {session}',
  'session.number': 'Session {number}',
  'session.unnumbered': 'Session',
  'card.unread': { one: 'unread note', other: '{count} unread notes' },
  'card.openFolder': 'Open folder: {title}',
  'card.options': 'Options for {title}',
  'menu.details': 'Details',
  'menu.notifications': "This session's notifications",
  'menu.rename': 'Rename',
  'menu.hide': 'Clear from list',
  'menu.forget': 'Delete from history',
  'rename.title': 'Rename session',
  'rename.label': 'Name',
  'rename.hint': 'Leave it empty to show “{fallback}” again. Only you see this name.',
  'rename.save': 'Save',
  'toast.approved': 'Connection approved',
  'toast.revoked': 'Connection removed',
  'toast.repaired': 'Hook settings updated',
  'toast.limitsOn': 'Klauvie now reads plan limits',
  'toast.limitsPluginOn': 'Plugin added. Limits arrive with your next new Claude chat',
  'toast.limitsOff': 'Klauvie no longer reads plan limits',
  'toast.hidden': 'Cleared from the list. It comes back if the session shows new activity.',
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
  'drawer.explainQuestion': 'What does Dismiss do?',
  'drawer.explainRest':
    "only closes the notification; it doesn't answer anything or change the agent's state. Opening this panel marks its notes as read. You can mark them unread again in Notifications.",
  'drawer.noOpen': 'No open notifications for this session.',
  'drawer.hint': "Dismissed notes move to Dismissed. The agent isn't affected.",
  'drawer.dismissed': 'Dismissed',
  'drawer.dismiss': 'Dismiss',
  'drawer.noteUnread': 'unread',
  'drawer.noteRead': 'read {when}',
  'drawer.noteDismissed': 'dismissed {when}',
  'drawer.goToSession': 'Go to session',
  'drawer.goHint': 'Shows this chat in its VS Code window. Sends nothing.',
  'drawer.goBusy': 'Looking for the chat in VS Code…',
  'drawer.openFolder': 'Open folder',

  // ---- integrations
  'integrations.loadFailed': "Integrations couldn't be read.",
  'integrations.trustLoadFailed.title': "Connection approvals couldn't be read.",
  'integrations.trustLoadFailed.body': 'In this run, Klauvie acts as if no connection is approved.',
  'integrations.lead':
    "Klauvie turns a configuration's events into status and notifications only if you approve it. Hook files change only when you confirm it separately.",
  'integrations.check': 'Check connection',
  'integrations.recheck': 'Check again',
  'integrations.cancel': 'Cancel',
  'integrations.notFound': 'No {provider} configuration was found on this computer.',
  'integrations.unreadable':
    "The {provider} configuration folder couldn't be read, so Klauvie can't tell its status.",
  'integrations.installed.both': 'The program and the VS Code extension are installed',
  'integrations.installed.program': 'The program is installed',
  'integrations.installed.extension': 'The VS Code extension is installed',
  'integrations.installed.none': 'Not found on this computer',
  'integrations.installed.unknown': "Klauvie couldn't tell whether it is installed",
  'integrations.state.notInstalled': 'Not set up',
  'integrations.state.undetermined': 'Status unknown',
  'integrations.state.waitingForActivity': 'Waiting for first activity',
  'integrations.state.checking': 'Checking',
  'integrations.state.approvalNeeded': 'Waiting for approval',
  'integrations.state.connected': 'Connected',
  'integrations.state.problem': 'Connection problem',
  'integrations.stateHint.notInstalled':
    "This configuration has no Klauvie hook, so Klauvie doesn't monitor it.",
  'integrations.stateHint.undetermined':
    "Klauvie can't tell yet whether this connection works. Check the connection.",
  'integrations.stateHint.waitingForActivity':
    'The hook is in place. Klauvie verifies the connection when a panel conversation finishes a reply; you approve it after that.',
  'integrations.stateHint.checking': 'Reading the hook settings. This takes a few seconds.',
  'integrations.stateHint.approvalNeeded':
    'The hook reaches Klauvie. Connect to choose which events Klauvie may turn into status and notifications.',
  'integrations.stateHint.connected':
    'Klauvie monitors the events you approved from this configuration.',
  'integrations.stateHint.problem':
    "Klauvie can't receive events from this configuration right now. Nothing you approved was removed.",
  'integrations.stateHint.reapproval':
    'The approval no longer matches this configuration or the current contract, so nothing is monitored. Approve again to resume.',
  'integrations.facts.surface': 'Supported surface',
  'integrations.facts.allowed': 'Events that can be allowed',
  'integrations.declared': '{surface} (declared)',
  'integrations.action.connect': 'Connect…',
  'integrations.action.reapprove': 'Approve again…',
  'integrations.permissions.title': 'Allowed events',
  'integrations.permissions.none': 'No event is allowed right now.',
  'integrations.permissions.change': 'Change permissions…',
  'integrations.permissions.verifyFirst':
    'To change permissions, let a panel conversation finish a reply first, then check again.',
  'integrations.addable': 'Not monitored: {events}.',
  'integrations.timeLimit':
    'The hooks work with an older time limit, so an event can get lost when the computer is busy. If you renew it, Codex asks you to trust the hooks again.',
  'integrations.action.renewTimeLimit': 'Renew time limit…',
  'integrations.action.repair': 'Repair…',
  'integrations.action.addHook': 'Add hook…',
  'bridge.add': 'Add to VS Code…',
  'bridge.update': 'Update…',
  'bridge.looking': 'Looking at the VS Code extensions…',
  'bridge.lookAgain': 'Look again',
  'bridge.reloadHow': 'How do I reload a window?',
  'bridge.setup.title': 'Add Klauvie Bridge to VS Code',
  'bridge.setup.updateTitle': 'Update Klauvie Bridge',
  'bridge.setup.body':
    "Klauvie Bridge is Klauvie's own small extension. “Go to session” uses it to open the right window and chat.",
  'bridge.setup.where': 'It goes into: {editors}',
  'bridge.setup.source':
    'The extension comes from the Klauvie folder on this computer. Klauvie downloads nothing.',
  'bridge.setup.reload': 'VS Code windows that are open now may need a reload afterwards.',
  'bridge.setup.reloadUpdate':
    'VS Code windows that are open now keep the old version until you reload them.',
  'bridge.setup.technical':
    "VS Code's own command line installs the klauvie.klauvie-bridge extension. To remove it later, use the Extensions view in VS Code.",
  'bridge.setup.confirm': 'Add extension',
  'bridge.setup.updateConfirm': 'Update extension',
  'bridge.setup.busy': 'VS Code is working…',
  'integrations.setup.title': 'Update hook settings',
  'integrations.setup.body':
    'Klauvie will put a small entry in one {provider} settings file. With it, {provider} lets Klauvie know when something happens.',
  'integrations.setup.removeBody':
    "Klauvie's own entries will be taken out of the {provider} settings file, and your approval to monitor will be withdrawn. New events won't produce status or notifications. Past records and open notifications stay.",
  'integrations.setup.limitsStay': 'Plan limits stay on. You can turn them off separately.',
  'integrations.setup.technical': 'Technical details',
  'integrations.setup.added': 'Hooks to add: {events}',
  'integrations.setup.updated': 'Hooks to renew: {events}',
  'integrations.setup.removed': 'Hooks to remove: {events}',
  'integrations.setup.backup':
    'A backup of the file stays in the same folder. Other settings and hooks are not touched.',
  'integrations.setup.newFile': "The file doesn't exist yet and will be created.",
  'integrations.setup.codexReview':
    'Codex asks you to trust changed hooks again. You give that approval in Codex.',
  'integrations.setup.approvals': 'The approvals you gave in Klauvie stay as they are.',
  'integrations.setup.confirm': 'Update file',
  'integrations.limits.plugin': 'Claude usage limits',
  'integrations.limits.plugin.notInstalled':
    'Claude Code can report your 5-hour and weekly limits to Klauvie after each answer, in VS Code and in the terminal. Klauvie never sees or stores your sign-in. Claude Code updates may affect this feature.',
  'integrations.limits.plugin.installed':
    'Klauvie gets your limits from Claude Code’s answers. A chat that is already open starts reporting once you reopen it.',
  'integrations.limits.plugin.outdated':
    'The plugin is out of date or Klauvie has moved, so limits may not arrive. Renew it to fix that.',
  'integrations.limits.plugin.unreadable':
    "Something Klauvie doesn't recognise is in the plugin's place, or it can't be read. Klauvie leaves it alone.",
  'integrations.limits.pluginInstall': 'Turn on limits…',
  'integrations.limits.pluginRenew': 'Renew plugin…',
  'integrations.limits.pluginRemove': 'Turn off limits…',
  'integrations.limits.pluginInstallTitle': 'Turn on Claude usage limits',
  'integrations.limits.pluginHow':
    'Klauvie adds a small plugin to Claude Code. As Claude answers, the plugin passes your remaining 5-hour and weekly limits to Klauvie on this computer.',
  'integrations.limits.pluginPrivacy':
    "It sends no request or message to Claude and doesn't read your chats or your sign-in.",
  'integrations.limits.pluginWhen':
    'It needs Claude Code 2.1.287 or later. It works in new chats; a chat that is already open starts once you reopen it.',
  'integrations.limits.pluginExperimental':
    'This feature is experimental. Limits may stop showing up after a Claude Code update. You can turn it off here at any time.',
  'integrations.limits.pluginConfirm': 'Add plugin',
  'integrations.limits.pluginRemoveTitle': 'Turn off Claude usage limits',
  'integrations.limits.pluginRemoveBody':
    'The plugin Klauvie added to Claude Code will be deleted.',
  'integrations.limits.pluginRemoveWhen':
    'Open chats may keep reporting limits until you reopen them. Your other settings and approvals stay as they are.',
  'integrations.limits.pluginRemoveConfirm': 'Remove plugin',
  'integrations.limits.account': 'Plan limits from your account',
  'integrations.limits.accountOff':
    'Klauvie can show how much of your Claude plan is left, whether you chat in VS Code or in the terminal.',
  'integrations.limits.accountOn':
    'Klauvie asks your Claude account how much is left while Claude is in use, at most every 5 minutes.',
  'integrations.limits.accountStart': 'Read limits…',
  'integrations.limits.accountStop': 'Stop reading limits',
  'integrations.limits.accountTitle': 'Read Claude plan limits',
  'integrations.limits.accountConfirm': 'Start reading',
  'integrations.limits.accountHow':
    "Klauvie briefly opens the Claude program you already have and asks it only for your limits. It sends no message to Claude and doesn't touch your chats. Claude's own program uses your sign-in; Klauvie never sees it.",
  'integrations.limits.accountWhen':
    'It asks once now, then only while Claude is in use, at most every 5 minutes. You can stop it here at any time.',
  'integrations.limits.accountExperimental':
    'Claude calls this query experimental. If it changes, limits may stop showing up until Klauvie is updated.',
  'integrations.limits.terminal': 'Plan limits from the terminal',
  'integrations.limits.notInstalled':
    "Claude's status line can report limits, but only in terminal sessions.",
  'integrations.limits.installed':
    'Klauvie gets limits from the status line of your Claude terminal sessions.',
  'integrations.limits.outdated':
    'Klauvie has moved since this was set up, so limits no longer arrive. Repair it to read them again.',
  'integrations.limits.unreadable':
    "Claude's status line setting was edited by hand or can't be read, so Klauvie leaves it alone.",
  'integrations.limits.install': 'Set up for the terminal…',
  'integrations.limits.repair': 'Repair for the terminal…',
  'integrations.limits.remove': 'Remove from the terminal…',
  'integrations.limits.installTitle': 'Read plan limits from the terminal',
  'integrations.limits.installBody':
    "Claude's status line will pass your remaining plan limits and the session name to Klauvie on this computer.",
  'integrations.limits.removeTitle': 'Stop reading plan limits from the terminal',
  'integrations.limits.removeBody': "Klauvie's part of Claude's status line will be removed.",
  'integrations.limits.ownKept': 'Your own status line keeps working and looks the same.',
  'integrations.limits.ownRestored': 'Your own status line is put back exactly as it was.',
  'integrations.remove.ask': 'Remove connection…',
  'integrations.remove.group': 'Remove connection',
  'integrations.remove.confirm': 'Remove connection',
  'integrations.remove.body':
    "This only removes Klauvie's approval to monitor this configuration. New events won't produce status or notifications; past records and open notifications stay. Hook files are not touched.",
  'integrations.others': 'Project-specific configurations',
  'integrations.restart.title': 'First setup',
  'integrations.restart.body':
    'Go through the setup steps again. Your approvals, hook settings, session history and preferences stay as they are.',
  'integrations.restart.action': 'Restart setup',
  'integrations.advanced': 'Advanced details',
  'integrations.detail.directory': 'Folder',
  'integrations.detail.scope': 'Scope',
  'integrations.detail.id': 'Configuration',
  'integrations.detail.check': 'Last check',
  'integrations.detail.notFound': 'Not found on this computer.',
  'integrations.detail.firstEvent': 'Panel event',
  'integrations.detail.firstEventBody':
    "The hook and Klauvie's receiver answer, but no panel event has arrived in this run yet. It will be confirmed after the next finished turn.",
  'integrations.detail.approval': 'Approval',
  'integrations.detail.approvedAt': '{when} · contract version {version}',
  'integrations.detail.selected': 'Selected events',
  'integrations.detail.withdrawn': 'Inactive',
  'integrations.detail.withdrawnBody': '{events}: the contract no longer allows them.',
  'integrations.scope.user': 'User settings',
  'integrations.scope.project': 'Project settings',

  'capability.stop': 'Ready to review (Stop)',
  'capability.claudeWrite': 'File edit activity (Write)',
  'capability.claudePermissionRequest': 'Permission requests',
  'capability.claudeAskUserQuestion': 'Questions',
  'capability.codexRequestUserInput': 'Codex questions',
  'capability.subagents': 'Subagents starting and finishing',
  'capability.interrupt': 'Stopped turns (Interrupt)',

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
    'The Klauvie hook is missing or outdated. Repair shows you what would change in the file first.',
  'integrations.health.unknown.label': "The check couldn't finish.",
  'integrations.health.unknown.hint': 'Check again.',
  'integrations.health.disconnected.label': 'No Klauvie hook.',
  'integrations.health.disconnected.hint':
    'No hook that sends events to Klauvie was found in this configuration.',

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
  'integrations.codex.twoApprovals':
    'Codex asks for two separate approvals. 1) In the Codex Hooks screen, trust only hooks that run klauvie-hook.exe from Klauvie’s folder; if the hook command changes, Codex asks for trust again. 2) Then give Klauvie’s approval. Klauvie doesn’t grant or change Codex’s trust.',

  // ---- notification centre (KL-011)
  'center.search.label': 'Search notifications',
  'center.search.placeholder': 'Search projects and questions',
  'center.search.clear': 'Clear search',
  'center.tabs': 'Show notifications',
  'center.tab.new': 'New',
  'center.tab.earlier': 'Earlier',
  'center.actions': 'Notification actions',
  'center.resize': 'Resize the notification panel',
  'center.markAllRead': 'Mark all as read',
  'center.clearHistory': 'Clear history',
  'center.today': 'Today',
  'center.yesterday': 'Yesterday',
  'center.list': 'Notifications',
  'center.loading': 'Loading notifications',
  'center.loadFailed': "Notifications couldn't be loaded. Your agents aren't affected.",
  'center.summary': {
    one: '{count} notification',
    other: '{count} notifications',
  },
  'center.shown': 'Showing {shown} of {total}',
  'center.capped': 'Showing the newest {max}. Narrow the filters to reach older ones.',
  'count.notifications': { one: '{count} notification', other: '{count} notifications' },

  'center.select.row': 'Select: {project}, {kind}, {when}',
  'center.select.all': 'Select all shown',
  'center.select.count': { one: '{count} selected', other: '{count} selected' },
  'center.select.clear': 'Clear selection',
  'center.select.allShown': {
    one: 'The notification shown is selected.',
    other: 'All {count} shown are selected.',
  },
  'center.select.pickMatching': 'Select all {total} that match',
  'center.select.matchingOn': {
    one: 'The one notification matching these filters is selected.',
    other:
      'All {count} notifications matching these filters are selected, including those not shown.',
  },
  'center.select.onlyShown': 'Select only the ones shown',
  'center.bulk': 'Actions for the selection',
  'center.act.markRead': 'Mark as read',
  'center.act.markUnread': 'Mark as unread',
  'center.act.delete': 'Delete',

  'center.row.markRead': 'Mark as read: {project}',
  'center.row.markUnread': 'Mark as unread: {project}',
  'center.row.delete': 'Delete: {project}',
  'center.row.open': 'Open details: {project}',
  'center.row.go': 'Go to session: {project}',
  'center.row.show': 'Show content: {project}',
  'center.row.hide': 'Hide content: {project}',
  'center.row.show.short': 'Content',
  'center.row.hide.short': 'Hide',
  'center.row.noContent': 'No question or permission text was saved for this note.',
  'center.state.unread': 'Unread',
  'center.state.read': 'Read',
  'center.state.dismissed': 'Dismissed',

  'center.empty.filtered.title': 'Nothing matches that.',
  'center.empty.filtered.body': 'Try other words.',
  'center.empty.unread.title': 'All caught up, {nickname}.',
  'center.empty.unread.body': 'No new notes. The ones you have read are under Earlier.',
  'center.empty.earlier.title': 'Nothing earlier yet.',
  'center.empty.earlier.body': 'Notes you have read or put away wait here until you clear them.',

  'center.toast.markRead': {
    one: '{count} notification marked as read',
    other: '{count} notifications marked as read',
  },
  'center.toast.markUnread': {
    one: '{count} notification marked as unread',
    other: '{count} notifications marked as unread',
  },
  'center.toast.dismiss': {
    one: '{count} notification dismissed',
    other: '{count} notifications dismissed',
  },
  'center.toast.delete': {
    one: '{count} notification deleted',
    other: '{count} notifications deleted',
  },
  'center.toast.none': 'Nothing needed changing.',
  'center.toast.partial': 'Changed {count} so far. Run it again to finish.',

  'center.confirm.markRead.title': {
    one: 'Mark {count} notification as read?',
    other: 'Mark {count} notifications as read?',
  },
  'center.confirm.markRead.action': 'Mark as read',
  'center.confirm.markUnread.title': {
    one: 'Mark {count} notification as unread?',
    other: 'Mark {count} notifications as unread?',
  },
  'center.confirm.markUnread.action': 'Mark as unread',
  'center.confirm.dismiss.title': {
    one: 'Dismiss {count} notification?',
    other: 'Dismiss {count} notifications?',
  },
  'center.confirm.dismiss.action': 'Dismiss',
  'center.confirm.delete.title': {
    one: 'Delete {count} notification?',
    other: 'Delete {count} notifications?',
  },
  'center.confirm.delete.action': 'Delete permanently',
  'center.confirm.markAllRead.title': {
    one: 'Mark {count} unread notification as read?',
    other: 'Mark all {count} unread notifications as read?',
  },
  'center.confirm.markAllRead.action': 'Mark all as read',
  'center.confirm.clearHistory.title': {
    one: 'Clear {count} earlier notification?',
    other: 'Clear all {count} earlier notifications?',
  },
  'center.confirm.clearHistory.action': 'Clear history',
  'center.confirm.scope.selection': 'Applies to exactly the notifications you selected.',
  'center.confirm.scope.filtered':
    'Applies to everything matching the current tab and search, not only the ones loaded on screen.',
  'center.confirm.scope.history':
    'Applies to every notification it names, not only the ones that match your search.',
  'center.confirm.permanent':
    "This can't be undone. The notifications and the question and permission text saved with them are removed from Klauvie. Sessions and agents aren't affected.",
  'center.confirm.keeps': "Sessions and agents aren't affected.",
  'center.confirm.working': 'Working…',

  // ---- errors (typed backend errors are mapped to these; the error kinds themselves never change)
  'error.busy': 'Klauvie is busy right now. Try again in a moment.',
  'error.timeout': 'No response in time. Try again.',
  'error.shuttingDown': 'Klauvie is closing.',
  'error.alreadyRunning': 'Klauvie is already open in another window.',
  'error.runtimeUnavailable': 'Monitoring is stopped right now. Choose Try again.',
  'error.invalidInput': 'This item is no longer valid. The list was refreshed.',
  'error.invalidName': 'Use up to 64 characters, without line breaks or hidden control characters.',
  'error.notFound': 'This item is no longer in the list. The list was refreshed.',
  'error.rateLimited': 'Wait a moment and try again.',
  'error.pageNotOpened': "The browser couldn't be started. Try again.",
  'error.update.unreachable':
    "GitHub couldn't be reached. Check your internet connection and try again.",
  'error.update.tooManyRequests':
    'GitHub has answered too many questions from this network. Try again in an hour.',
  'error.update.unexpectedAnswer':
    "GitHub's answer couldn't be read, so it's unknown whether a newer version exists. Try again later.",
  'error.update.unsupported':
    "This computer can't check for updates. The release notes page lists every version.",
  'error.onboardingMoved': 'The setup has already moved on. Try again to see the current step.',
  'error.storage': "The local record couldn't be read or written.",
  'error.internal': 'Klauvie ran into an unexpected error. Try again.',
  'error.folder.noWorkspace': "This session's workspace is unknown.",
  'error.folder.invalid': "The workspace isn't a valid local folder.",
  'error.folder.networkLocation': "Network locations aren't opened, for security.",
  'error.folder.notFound': 'Folder not found. It may have been moved or deleted.',
  'error.folder.openFailed': "File Explorer couldn't be started. Try again.",
  'error.folder.unsupported': "Opening folders isn't supported on this system.",
  'error.session.noBridge':
    "No open VS Code window has Klauvie's extension. Install it, or reload the window.",
  'error.session.noWindow': "This project isn't open in VS Code. Open it there, then try again.",
  'error.session.elsewhere':
    "This session runs in a terminal or in a window Klauvie can't reach. Continue there.",
  'error.session.ambiguous':
    'This project is open in more than one window. Nothing was opened, to avoid the wrong chat. Close one, then try again.',
  'error.session.noAnswer':
    "Klauvie couldn't tell which window has this chat, so nothing was opened. Try again.",
  'error.session.notFound':
    "This chat is no longer in the provider's history. Klauvie still has its own record.",
  'error.session.notRunning':
    "This chat isn't open right now. You can open it from Claude Code's chat history.",
  'error.session.notFocused':
    "The right VS Code window didn't come to the front. Switch to it, then try again.",
  'error.session.notOpened':
    "VS Code didn't open the chat. If it asks for permission, answer it and try again.",
  'error.session.unsupported': "This kind of session can't be shown in VS Code.",
  'error.trust.notApproved': 'Pick the events to approve first.',
  'error.trust.healthNotVerified': 'Check the connection first. Approval needs a verified check.',
  'error.trust.capabilityNotAllowed': "The selected event isn't allowed on this surface.",
  'error.trust.unsupportedDirectory': "This configuration folder isn't supported.",
  'error.trust.configurationNotFound': 'This configuration is no longer on this computer.',
  'error.setup.expired': 'This confirmation has expired. Try again.',
  'error.setup.nothingToChange': 'The settings are already up to date. Check the connection again.',
  'error.setup.changed': "The file changed in the meantime, so it wasn't overwritten. Try again.",
  'error.setup.conflict':
    'The file has a hand-edited or duplicate Klauvie entry. Remove it, then try again.',
  'error.setup.invalidSettings':
    "The settings file couldn't be read. Fix it to match the provider's format, then try again.",
  'error.setup.forwarderMissing':
    "Klauvie's hook program is missing. Reinstall Klauvie, then try again.",
  'error.setup.unsafeLocation':
    "The settings file is a link or in an unsupported location, so it wasn't changed.",
  'error.setup.fileAccess':
    "The settings file couldn't be written. Check that no other program has it open.",
  'error.bridge.packageMissing':
    "The extension's file isn't next to Klauvie, so nothing was added. Klauvie can watch without it.",
  'error.bridge.noEditor':
    "VS Code isn't where it was a moment ago, so nothing was added. Scan again.",
  'error.bridge.refused':
    "VS Code couldn't add the extension. If VS Code is updating, let it finish, then try again.",
  'error.bridge.unfinished':
    "VS Code finished, but the extension isn't there. Open VS Code once, then try again.",
  // ---- desktop popup (KL-012). Kind and place only; the question or command stays in the app.
  'popup.region': 'Klauvie notification',
  'popup.title.question': '{provider} has a question',
  'popup.title.permission': '{provider} is asking for permission',
  'popup.title.attention': '{provider} needs your attention',
  'popup.title.review': '{provider} is ready to review',
  'popup.project': 'Project: {project}',
  'popup.hint': 'Details are in Klauvie.',
  'popup.open': 'Open notification',
  'popup.openApp': 'Open Klauvie',
  'popup.goBusy': 'Looking in VS Code…',
  'popup.close': 'Close popup',
  'popup.closeHint': 'Close popup. The notification stays unread.',
  'popup.more': { one: '+{count} more waiting', other: '+{count} more waiting' },
  'center.focus.gone': 'That notification is no longer in the list.',
  // ---- Vie settings (KL-014G; design/VIE_SETTINGS.md)
  'settings.back': 'Back',
  'settings.general': 'General',
  'settings.languageHint': "Klauvie's windows and tray menu use this language.",
  'settings.sections': 'Settings sections',
  'settings.vie': 'Vie and personalization',
  'settings.notifications': 'Notifications',
  'settings.integrations': 'Integrations',
  'settings.privacy': 'Privacy and data',
  'settings.about': 'About',
  'settings.limits': 'Plan limit notices',
  'settings.limitsHint':
    'Tells you at 75%, 90% and 100% used, and when a limit resets. Once per period.',
  'settings.limitsFailed': "Couldn't read this setting.",
  'settings.tryHint': 'Opens the Sessions screen, where Vie plays each one.',
  'settings.events.title': 'What you hear about',
  'settings.events.hint':
    'Klauvie only tells you about the events you approved for each tool. The approvals are in Integrations.',
  'settings.events.action': 'Open Integrations',
  'settings.kept.title': 'What Klauvie keeps',
  'settings.kept.yes':
    'For each session: its name, project, state and times, and the notifications it sent. A notification can hold the question you were asked and its options, or a short summary of the command that needs permission.',
  'settings.kept.no':
    "It doesn't keep the messages you type, your conversations, your source code or terminal output.",
  'settings.kept.where':
    "All of it stays on this computer. Klauvie doesn't collect usage statistics.",
  'settings.clear.title': 'Session history',
  'settings.clear.hint':
    'Deletes every finished session and its notifications. Open sessions, your settings and your approvals stay.',
  'settings.about.body':
    'Shows what your Claude Code and Codex sessions are doing, on this computer.',
  'settings.about.failed': "Couldn't read this information.",
  'settings.about.version': 'Version',
  'settings.about.channel': 'Channel',
  'settings.about.channel.stable': 'Stable',
  'settings.about.channel.prerelease': 'Trial version',
  'settings.about.channel.development': 'In development, not published',
  'settings.about.links': 'On GitHub',
  'settings.about.linksHint': 'These open in your browser.',
  'settings.about.repository': 'GitHub repository',
  'settings.about.releaseNotes': 'Release notes',
  'settings.about.newIssue': 'Report a problem',
  'settings.updates.title': 'Updates',
  'settings.updates.hint':
    'Klauvie asks GitHub which versions are published. Nothing is downloaded or installed until you say so.',
  'settings.updates.automatic': 'Check automatically',
  'settings.updates.automaticHint': 'At most once a day, while Klauvie is open.',
  'settings.updates.check': 'Check for updates',
  'settings.updates.checking': 'Checking…',
  'settings.updates.noReleases': 'No version of Klauvie has been published yet.',
  'settings.updates.nothingNewer': 'No newer version has been published.',
  'settings.updates.newer': 'Klauvie {version} has been published.',
  'settings.updates.newerTrial': 'Klauvie {version} has been published as a trial version.',
  'settings.updates.offline':
    "This computer isn't connected to the internet. Klauvie keeps working without it.",
  'settings.updates.offer': 'Update to Klauvie {version}',
  'settings.updates.current': 'This version',
  'settings.updates.new': 'New version',
  'settings.updates.download': 'Update now',
  'settings.updates.later': 'Later',
  'settings.updates.downloading': 'Downloading the update',
  'settings.updates.progress': '{received} of {total}',
  'settings.updates.ready':
    "The update is downloaded and its signature is verified. Klauvie closes, installs it and opens again. Your Claude and Codex sessions keep running, but what happens in them while Klauvie is closed isn't recorded.",
  'settings.updates.install': 'Restart and install',
  'settings.updates.installing': 'Klauvie is closing to install the update…',
  'settings.updates.failed.unreachable':
    "The download didn't finish because the connection was lost. This version keeps working.",
  'settings.updates.failed.notAvailable':
    "This version can't be installed from here yet. Try again later.",
  'settings.updates.failed.notVerified':
    "The downloaded file isn't signed by Klauvie, so it was deleted and nothing was installed.",
  'settings.updates.failed.unexpectedSource':
    "The download led to an address that isn't Klauvie's, so it was stopped.",
  'settings.updates.failed.tooLarge':
    'The file is much larger than an update can be, so the download was stopped.',
  'settings.updates.failed.notStarted':
    "The installer couldn't be started. Check that the disk isn't full and try again.",
  'settings.updates.development':
    "This copy was built from the source code, so it doesn't update itself.",
  'settings.updates.noKey':
    "Installing updates isn't set up in this copy. You can download the new version from GitHub.",
  'settings.updates.openReleases': 'Open the releases page',
  'settings.updates.last': 'Last checked: {when}',
  'settings.updates.never': 'Not checked yet.',
  'settings.about.license': 'MIT license of the code',
  'settings.about.notices': 'Third-party licenses',
  'settings.about.noticesHint':
    'The licenses of the open-source packages in Klauvie. The texts are in their original language.',
  'settings.about.showNotices': 'Show licenses',
  'settings.about.hideNotices': 'Hide licenses',
  'settings.retention.legend': 'Keep finished history for',
  'settings.retention.seven': '7 days',
  'settings.retention.sevenHint': 'Less kept, less to look through.',
  'settings.retention.thirty': '30 days',
  'settings.retention.thirtyHint': 'A month to look back on.',
  'settings.retention.hint':
    'Everything stays on this computer. Older history is removed automatically.',
  'settings.retention.failed': "Couldn't read how long history is kept.",
  'settings.retention.saved': {
    one: 'History is now kept for {count} day.',
    other: 'History is now kept for {count} days.',
  },
  'settings.retention.confirm.title': 'Keep only the last 7 days?',
  'settings.retention.confirm.body':
    "Finished history older than 7 days is removed at the next cleanup, and older backups right away. This can't be undone.",
  'settings.retention.confirm.action': 'Keep 7 days',
  'vieSettings.nickname': 'What should Vie call you?',
  'vieSettings.nicknameHint': "Shown in Vie's speech bubble. Vie never says it out loud.",
  'vieSettings.preview': 'Preview',
  'vieSettings.activity': 'How lively is Vie?',
  'vieSettings.activity.quiet': 'Calm',
  'vieSettings.activity.quietHint': 'Blinks and breathes, and moves only when something needs you.',
  'vieSettings.activity.balanced': 'Balanced',
  'vieSettings.activity.balancedHint': 'Small animations now and then.',
  'vieSettings.activity.playful': 'Playful',
  'vieSettings.activity.playfulHint': 'More curious, with more surprises.',
  'vieSettings.voice': 'Voice lines',
  'vieSettings.voiceHint': 'Vie says each notification out loud, once.',
  'vieSettings.voiceTopics': 'When Vie speaks',
  'vieSettings.voiceRequests': 'Questions and permissions',
  'vieSettings.voiceReviews': 'Work ready to review',
  'vieSettings.voiceLimits': 'Plan limits',
  'vieSettings.voiceSetup': 'First setup',
  'vieSettings.easterEggs': 'Hidden animations and surprises',
  'vieSettings.mouseTracking': 'Follow the pointer',
  'vieSettings.mouseTrackingHint': 'Only inside this window.',
  'vieSettings.reducedMotion': 'Reduce motion',
  'vieSettings.reducedMotionHint': 'Vie keeps still and reacts with a pose.',
  'vieSettings.threeD': 'Show Vie in 3D',
  'vieSettings.threeDHint': 'Off shows a still picture and uses no graphics card.',
  'vieSettings.systemReduced': 'Your system asks for reduced motion, so Vie keeps still.',
  'vieSettings.slogan': 'Your little coding buddy',
  'vieSettings.volume': 'Volume',
  'vieSettings.voicePreview': 'Play a sample',
  'vieSettings.voicePreviewOff': 'Turn on voice lines to hear a sample.',
  'vieSettings.voicePreviewMissing': 'This build has no voice recordings, so Vie stays silent.',
  'vieSettings.voicePreviewBusy': 'Another line is playing. Try again when it ends.',
  'vieSettings.demo.title': 'Try the animations',
  'vieSettings.demo.hint':
    'Vie plays it on the Dashboard. Nothing is sent or saved, and a real notification always comes first.',
  'vieSettings.demo.reduced': 'Reduce motion is on, so Vie shows each one as a still pose.',
  'vieSettings.demo.main': 'Main animations',
  'vieSettings.demo.eggs': 'Easter eggs',
  'vieSettings.demo.interactions': 'Interactions',
  'vieSettings.demo.started': 'Playing: {name}',
  'vieSettings.demo.busy': 'Vie is busy with a notification. Try again in a moment.',
  'vieSettings.demo.noRoom': 'Not enough room for {name} at this window size. Try a wider window.',
  'vieSettings.demo.unavailable': 'Previews play on the Dashboard while Vie is shown in 3D.',
  'vieSettings.demo.A01_WakeUp': 'Wake up',
  'vieSettings.demo.A02_NotificationPull': 'Notification',
  'vieSettings.demo.A03_Celebration': 'Celebration',
  'vieSettings.demo.A04_Thinking': 'Approval wait',
  'vieSettings.demo.A05_Depleted': 'Out of energy',
  'vieSettings.demo.A06_Sleep': 'Sleep',
  'vieSettings.demo.A07_Idle': 'Idle gesture',
  'vieSettings.demo.R01_ReadyToReview': 'Ready to review',
  'vieSettings.demo.E01_Heart': 'Heart',
  'vieSettings.demo.E02_SleepAccident': 'Sleepy slip',
  'vieSettings.demo.E03_CuriousCursor': 'Curious pointer',
  'vieSettings.demo.E04_CatChase': 'Cat chase',
  'vieSettings.demo.E05_DogChase': 'Dog chase',
  'vieSettings.demo.E06_BirdChase': 'Bird chase',
  'vieSettings.demo.E07_GhostTrick': 'Ghost trick',
  'vieSettings.demo.E08_StarPlay': 'Star play',
  'vieSettings.demo.E09_ClickWave': 'Wave',
  'vieSettings.demo.E10_Tickle': 'Tickle',
  'vieSettings.demo.E11_ShortFlight': 'Short flight',
  'vieSettings.demo.I01_DragStretch': 'Drag',
  'vieSettings.demo.I02_ReleaseRebound': 'Rebound',
  'vieSettings.demo.I03_HeadPat': 'Head pat',
} as const satisfies Record<string, Message>;
