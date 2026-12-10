import type { SectionKind, SessionRef } from '../../api/types';

/** Where focus lands when the detail panel opens (§6.5): its title, notifications or tech. */
export type DrawerFocus = 'title' | 'notifications' | 'tech';

export type OpenSession = (session: SessionRef, focus?: DrawerFocus) => void;

/** Segment bar value: every section, or one of them. */
export type Segment = 'all' | SectionKind;
