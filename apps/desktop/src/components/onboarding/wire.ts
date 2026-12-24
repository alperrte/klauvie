import type { ConnectionStatus } from '../../api/types';

/**
 * How the setup draws a connection: whole only when Rust calls it connected, cut when it cannot
 * work, dotted while something is still open.
 */
export const WIRE: Record<ConnectionStatus, 'whole' | 'cut' | 'open'> = {
  connected: 'whole',
  notInstalled: 'cut',
  problem: 'cut',
  undetermined: 'open',
  checking: 'open',
  waitingForActivity: 'open',
  approvalNeeded: 'open',
};
