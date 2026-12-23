import type { SessionRef } from '../../api/types';

/** Where focus lands when the detail panel opens (§6.5): its title or its notifications. */
export type DrawerFocus = 'title' | 'notifications';

export type OpenSession = (session: SessionRef, focus?: DrawerFocus) => void;
