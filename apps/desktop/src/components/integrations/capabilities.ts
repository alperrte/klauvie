import type { Capability } from '../../api/types';
import type { MessageKey, Translate } from '../../i18n';

const CAPABILITY_KEY = {
  stop: 'capability.stop',
  claudeWrite: 'capability.claudeWrite',
  claudePermissionRequest: 'capability.claudePermissionRequest',
  claudeAskUserQuestion: 'capability.claudeAskUserQuestion',
  codexRequestUserInput: 'capability.codexRequestUserInput',
  subagents: 'capability.subagents',
  interrupt: 'capability.interrupt',
} as const satisfies Record<Capability, MessageKey>;

export function capabilityLabel(t: Translate, capability: Capability): string {
  return t(CAPABILITY_KEY[capability]);
}
