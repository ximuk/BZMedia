import type { ReactNode } from 'react';
import { OrnamentIcon } from '../icons';

type BaseProps = { title: string; desc: string; actions?: ReactNode; action?: ReactNode };

export function EmptyState({ title, desc, actions, action }: BaseProps) {
  const extra = actions ?? action;
  return (
    <div className="state-box" role="status">
      <div className="state-ornament" aria-hidden="true"><OrnamentIcon size={40} /></div>
      <h3>{title}</h3>
      <p>{desc}</p>
      {extra && <div className="state-actions">{extra}</div>}
    </div>
  );
}

export function ErrorState({ title, desc, onRetry, actions, action }: BaseProps & { onRetry: () => void }) {
  const extra = actions ?? action;
  return (
    <div className="state-box" role="alert">
      <div className="state-ornament" aria-hidden="true"><OrnamentIcon size={40} /></div>
      <h3>{title}</h3>
      <p>{desc}</p>
      <div className="state-actions">
        <button className="btn btn-primary" type="button" onClick={onRetry}>重新加载</button>
        {extra}
      </div>
    </div>
  );
}
