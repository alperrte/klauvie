// Type-level helpers: a message key decides which `{placeholders}` `t()` demands.
import type { en } from './messages/en';

export type MessageKey = keyof typeof en;

/** The placeholder names of one template: "{n} of {total}" -> "n" | "total". */
type Placeholders<S extends string> = S extends `${string}{${infer P}}${infer Rest}`
  ? P | Placeholders<Rest>
  : never;

/** A plural message also takes `count`, which selects the form. */
type NamesOf<M> = M extends { readonly other: infer O extends string }
  ? Placeholders<O> | 'count'
  : M extends string
    ? Placeholders<M>
    : never;

export type ParamNames<K extends MessageKey> = NamesOf<(typeof en)[K]>;

export type ParamValue = string | number;

type ParamsArgument<K extends MessageKey> = [ParamNames<K>] extends [never]
  ? []
  : [params: { readonly [P in ParamNames<K>]: ParamValue }];

/** `t('key')` or `t('key', { count: 3 })`; unknown keys and missing placeholders do not compile. */
export type Translate = <K extends MessageKey>(key: K, ...params: ParamsArgument<K>) => string;
