// Made by Klauvie. To remove it, use Klauvie's Integrations screen or delete this folder.
// It asks Claude for nothing: Claude Code reports the limits by itself after an answer.
const FORWARDER = __FORWARDER__;
const CONFIGURATION = __CONFIGURATION__;

export function register(on) {
  on("session.measure", async ($, e, next) => {
    // Only an answer grows the cost, so nothing older than the last answer is sent as new.
    const fresh = e.changed.includes("rateLimits") || e.changed.includes("cost");
    const windows = e.rateLimits.filter(
      ({ kind }) => kind === "five_hour" || kind === "seven_day",
    );
    if (fresh && windows.length > 0) {
      try {
        const { CLAUDE_CODE_SESSION_ID } = await $.process.hookEnv();
        const limits = windows.map(({ kind, percentUsed, resetsAt }) => [
          kind,
          {
            used_percentage: percentUsed,
            resets_at: resetsAt ? Math.floor(Date.parse(resetsAt) / 1000) : null,
          },
        ]);
        await $.process.run(
          [FORWARDER, "claude-statusline", "--configuration", CONFIGURATION],
          {
            stdin: JSON.stringify({
              session_id: CLAUDE_CODE_SESSION_ID,
              rate_limits: Object.fromEntries(limits),
            }),
            timeoutMs: 5000,
          },
        );
      } catch {
        // Klauvie is closed or gone. Claude must not notice.
      }
    }
    return next(e);
  });
}
