import { useId, type ReactNode } from 'react';

interface RowProps {
  title: string;
  /** A short word on the subject itself, such as how settled it is. */
  tag?: string;
  action?: ReactNode;
  children: ReactNode;
}

/** One subject of a card: its name, how it stands now and the way to change it. */
export function Row({ title, tag, action, children }: RowProps) {
  const id = useId();
  return (
    <section className="intg-row" aria-labelledby={id}>
      <h4 id={id}>
        {title}
        {tag && <span className="intg-tag">{tag}</span>}
      </h4>
      <div className="intg-row-body">{children}</div>
      {action ? <div className="intg-row-act">{action}</div> : null}
    </section>
  );
}
