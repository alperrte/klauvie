// Looks conversations up with Anthropic's own library. Reading a session returns more than
// Klauvie wants: the first prompt and a summary. Both are dropped here, in the only place that
// ever sees them.

import { getSessionInfo } from '@anthropic-ai/claude-agent-sdk';

/** Whether the project in `folder` has this conversation. */
export async function sessionExists(session: string, folder: string): Promise<boolean> {
  return (await getSessionInfo(session, { dir: folder })) !== undefined;
}

/** The conversation's own name, given by the user or by Claude. */
export async function sessionTitle(session: string): Promise<string | undefined> {
  return (await getSessionInfo(session))?.customTitle;
}
