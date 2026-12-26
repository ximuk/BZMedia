import { useEffect, useState } from 'react';
import { formatDate } from '../../api';
import { endpoints } from '../../endpoints';
import { IRefresh } from '../../icons';
import type { ActivityEvent } from '../../types';
import { currentAdmin, handleAdminError } from './AdminLayout';

type ActivityItem = { kind: string; at: number; ok?: boolean; text: string };

function kindText(kind: string): string {
  if (kind === 'scan') return '扫描';
  if (kind === 'playback') return '播放';
  if (kind === 'user') return '账号';
  if (kind === 'library') return '媒体库';
  return kind;
}

export default function ActivityView() {
  const [activity, setActivity] = useState<ActivityItem[]>([]);
  const [audit, setAudit] = useState<ActivityEvent[]>([]);
  const [kindFilter, setKindFilter] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const canAct = currentAdmin()?.isAdministrator === true;

  async function load() {
    setLoading(true);
    setError('');
    try {
      const [a, e] = await Promise.all([endpoints.activity({ pageSize: 500 }), endpoints.audit({ pageSize: 500 })]);
      setActivity(a.items || []);
      setAudit(e.items || []);
    } catch (err) {
      handleAdminError(err, '无法获取活动记录');
      setError(err instanceof Error ? err.message : '无法获取活动记录');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => { void load(); }, []);

  const kinds = Array.from(new Set([...activity.map((a) => a.kind), ...audit.map((e) => e.kind)])).sort();
  const filteredActivity = kindFilter ? activity.filter((a) => a.kind === kindFilter) : activity;
  const filteredAudit = kindFilter ? audit.filter((e) => e.kind === kindFilter) : audit;

  return (
    <div>
      <div className="bz-toolbar">
        <button className="btn btn-secondary" type="button" disabled={loading} onClick={() => void load()}>
          <IRefresh width={16} height={16} />刷新记录
        </button>
        <span className="bz-grow" />
        <span style={{ color: 'var(--text-dim)', fontSize: 'var(--text-xs)' }}>活动 {activity.length} 条 · 审计 {audit.length} 条</span>
      </div>

      {!canAct ? <div className="notice" role="alert"><strong>权限不足</strong><span>仅管理员可查看活动与审计记录。</span></div> : null}

      {error ? (
        <div className="state-box" role="alert">
          <h3>无法获取活动记录</h3>
          <p>{error}</p>
          <div className="state-actions"><button className="btn btn-primary" type="button" onClick={() => void load()}>重新加载</button></div>
        </div>
      ) : (
        <>
          <div className="chip-row" style={{ marginBottom: 'var(--space-4)' }} role="group" aria-label="事件类型筛选">
            <button type="button" className={'chip' + (kindFilter === '' ? ' active' : '')} aria-current={kindFilter === '' ? 'true' : undefined} onClick={() => setKindFilter('')}>全部类型</button>
            {kinds.map((k) => (
              <button key={k} type="button" className={'chip' + (kindFilter === k ? ' active' : '')} aria-current={kindFilter === k ? 'true' : undefined} onClick={() => setKindFilter(k)}>{kindText(k)}</button>
            ))}
          </div>

          <section className="surface panel" aria-labelledby="act-stream-title">
            <h2 id="act-stream-title">合并活动流<small>扫描 · 播放 · 账号事件</small></h2>
            {filteredActivity.length === 0 ? (
              <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>{loading ? '正在加载活动…' : '暂无符合条件的活动记录。'}</p>
            ) : (
              <div className="activity-list">
                {filteredActivity.map((item, i) => (
                  <div className="activity-row" key={'act-' + i}>
                    <span>{item.text}</span>
                    <small>{kindText(item.kind)} · {formatDate(item.at)}{item.ok === false ? ' · 失败' : ''}</small>
                  </div>
                ))}
              </div>
            )}
          </section>

          <section className="surface panel" aria-labelledby="act-audit-title">
            <h2 id="act-audit-title">账号审计事件<small>当前管理员可见</small></h2>
            {filteredAudit.length === 0 ? (
              <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>{loading ? '正在加载审计…' : '暂无符合条件的审计事件。'}</p>
            ) : (
              <div className="bz-table-wrap">
                <table className="bz-table">
                  <thead><tr><th>时间</th><th>类型</th><th>账号</th><th>事件</th><th>关联对象</th><th>结果</th></tr></thead>
                  <tbody>
                    {filteredAudit.map((e) => (
                      <tr key={e.id}>
                        <td>{formatDate(e.at)}</td>
                        <td><span className="bz-badge muted">{kindText(e.kind)}</span></td>
                        <td>{e.user_name || '—'}</td>
                        <td>{e.message}</td>
                        <td>{e.item_name || '—'}</td>
                        <td><span className={'bz-badge' + (e.ok ? '' : ' danger')}>{e.ok ? '成功' : '失败'}</span></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>
        </>
      )}
    </div>
  );
}
