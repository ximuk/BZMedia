import { useEffect, useState } from 'react';
import { formatDate } from '../../api';
import { endpoints } from '../../endpoints';
import { IRefresh } from '../../icons';
import type { JobRecord } from '../../types';
import { currentAdmin, handleAdminError, toast } from './AdminLayout';

const FILTERS = [
  { value: '', label: '全部' },
  { value: 'running', label: '运行中' },
  { value: 'completed', label: '已完成' },
  { value: 'failed', label: '失败' },
  { value: 'cancelled', label: '已取消' },
];

function statusLabel(status: string): string {
  if (status === 'running') return '运行中';
  if (status === 'completed') return '已完成';
  if (status === 'failed') return '失败';
  if (status === 'cancelled') return '已取消';
  return status;
}

function statusClass(status: string): string {
  if (status === 'failed') return 'bz-badge danger';
  if (status === 'cancelled') return 'bz-badge muted';
  return 'bz-badge';
}

function jobTypeLabel(type: string): string {
  if (type === 'scan') return '全库扫描';
  if (type === 'scan-library') return '媒体库扫描';
  return type;
}

export default function JobsView() {
  const [jobs, setJobs] = useState<JobRecord[]>([]);
  const [tasks, setTasks] = useState<{ id: string; name: string; enabled: boolean; schedule: string }[]>([]);
  const [statusFilter, setStatusFilter] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const canAct = currentAdmin()?.isAdministrator === true;

  async function load(filter = statusFilter) {
    setLoading(true);
    setError('');
    try {
      const [j, t] = await Promise.all([
        endpoints.jobs({ status: filter || undefined, pageSize: 500 }),
        endpoints.scheduledTasks(),
      ]);
      setJobs(j.items || []);
      setTasks(t.items || []);
    } catch (e) {
      handleAdminError(e, '无法获取作业列表');
      setError(e instanceof Error ? e.message : '无法获取作业列表');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => { void load(''); }, []);

  async function scanAll() {
    setBusy(true);
    try {
      const res = await endpoints.triggerScan();
      toast('扫描完成，共 ' + (res.items || 0) + ' 个媒体条目');
      await load();
    } catch (e) {
      handleAdminError(e, '扫描全库失败');
    } finally {
      setBusy(false);
    }
  }

  async function cancel(job: JobRecord) {
    if (!window.confirm('确定取消作业「' + job.id.slice(0, 8) + '」吗？')) return;
    setBusy(true);
    try {
      const res = await endpoints.cancelJob(job.id);
      toast(res.cancelled ? '作业已取消' : '作业已结束，无需取消');
      await load();
    } catch (e) {
      handleAdminError(e, '取消作业失败');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div>
      <div className="bz-toolbar">
        <button className="btn btn-primary" type="button" disabled={!canAct || busy} onClick={() => void scanAll()}>
          <IRefresh width={16} height={16} />立即扫描全库
        </button>
        <span className="bz-grow" />
        <span style={{ color: 'var(--text-dim)', fontSize: 'var(--text-xs)' }}>共 {jobs.length} 条作业记录</span>
      </div>

      {!canAct ? <div className="notice" role="alert"><strong>权限不足</strong><span>仅管理员可查看与操作作业。</span></div> : null}

      {error ? (
        <div className="state-box" role="alert">
          <h3>无法获取作业列表</h3>
          <p>{error}</p>
          <div className="state-actions"><button className="btn btn-primary" type="button" onClick={() => void load()}>重新加载</button></div>
        </div>
      ) : (
        <>
          <div className="chip-row" style={{ marginBottom: 'var(--space-4)' }} role="group" aria-label="作业状态筛选">
            {FILTERS.map((f) => (
              <button key={f.value} type="button" className={'chip' + (statusFilter === f.value ? ' active' : '')} aria-current={statusFilter === f.value ? 'true' : undefined} onClick={() => { setStatusFilter(f.value); void load(f.value); }}>
                {f.label}
              </button>
            ))}
          </div>

          <section className="surface panel" aria-labelledby="jobs-title">
            <h2 id="jobs-title">作业记录<small>按状态筛选</small></h2>
            {jobs.length === 0 ? (
              <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>{loading ? '正在加载作业…' : '暂无符合条件的作业记录。'}</p>
            ) : (
              <div className="bz-table-wrap">
                <table className="bz-table">
                  <thead>
                    <tr><th>作业 ID</th><th>类型</th><th>状态</th><th>开始时间</th><th>结束时间</th><th>进度</th><th>说明</th><th>操作</th></tr>
                  </thead>
                  <tbody>
                    {jobs.map((job) => (
                      <tr key={job.id}>
                        <td title={job.id}>{job.id.slice(0, 8)}</td>
                        <td>{jobTypeLabel(job.job_type)}</td>
                        <td><span className={statusClass(job.status)}>{statusLabel(job.status)}</span></td>
                        <td>{formatDate(job.started_at)}</td>
                        <td>{job.finished_at ? formatDate(job.finished_at) : '—'}</td>
                        <td className="num">{job.processed} / {job.total}</td>
                        <td>{job.message || '—'}</td>
                        <td>
                          {job.status === 'running' ? (
                            <button className="bz-mini-btn danger" type="button" disabled={!canAct || busy} onClick={() => void cancel(job)}>取消</button>
                          ) : '—'}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>

          <section className="surface panel" aria-labelledby="tasks-title">
            <h2 id="tasks-title">内置任务定义<small>由服务内置调度</small></h2>
            {tasks.length === 0 ? (
              <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>暂无内置任务定义。</p>
            ) : (
              <div className="bz-table-wrap">
                <table className="bz-table">
                  <thead><tr><th>任务名称</th><th>触发方式</th><th>状态</th></tr></thead>
                  <tbody>
                    {tasks.map((t) => (
                      <tr key={t.id}>
                        <td><strong>{t.name}</strong></td>
                        <td>{t.schedule}</td>
                        <td><span className={'bz-badge' + (t.enabled ? '' : ' muted')}>{t.enabled ? '已启用' : '已停用'}</span></td>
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
