import { useEffect, useState, type FormEvent, type ReactNode } from 'react';
import { formatDate } from '../../api';
import { endpoints } from '../../endpoints';
import { IClose, IRefresh } from '../../icons';
import type { ItemDto, JobRecord, ScheduledTaskPlan } from '../../types';
import { currentAdmin, handleAdminError, toast } from './AdminLayout';

const FILTERS = [
  { value: '', label: '全部' },
  { value: 'running', label: '运行中' },
  { value: 'completed', label: '已完成' },
  { value: 'failed', label: '失败' },
  { value: 'cancelled', label: '已取消' },
];

const SCHEDULE_META = [
  { id: 'startup-scan', name: '启动时全量扫描', schedule: '服务启动时' },
  { id: 'periodic-scan', name: '周期全量扫描', schedule: '按间隔触发', defaultInterval: 30, minInterval: 5 },
  { id: 'metadata-refresh', name: '周期元数据刷新', schedule: '按间隔触发', defaultInterval: 60, minInterval: 1 },
];

interface ScheduledTaskView {
  id: string;
  name: string;
  enabled: boolean;
  schedule: string;
  intervalMinutes?: number;
}

interface TaskDraft { enabled: boolean; interval: string; }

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
  if (type === 'metadata-refresh') return '元数据刷新';
  if (type === 'metadata-scrape') return '定向元数据刮削';
  return type;
}

function Modal({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="modal-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal-card modal-card-wide" role="dialog" aria-modal="true" aria-label={title}>
        <div className="modal-head">
          <h2>{title}</h2>
          <button className="bz-mini-btn" type="button" aria-label="关闭" onClick={onClose}><IClose width={15} height={15} /></button>
        </div>
        {children}
      </div>
    </div>
  );
}

export default function JobsView() {
  const [jobs, setJobs] = useState<JobRecord[]>([]);
  const [tasks, setTasks] = useState<ScheduledTaskView[]>([]);
  const [drafts, setDrafts] = useState<Record<string, TaskDraft>>({});
  const [statusFilter, setStatusFilter] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [busyId, setBusyId] = useState("");
  const [scrapeOpen, setScrapeOpen] = useState(false);
  const [targetText, setTargetText] = useState("");
  const [candidates, setCandidates] = useState<ItemDto[]>([]);
  const [loadingCandidates, setLoadingCandidates] = useState(false);
  const [scraping, setScraping] = useState(false);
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
      const list = t.items || [];
      const details = await Promise.allSettled(SCHEDULE_META.map((m) => endpoints.scheduledTask(m.id)));
      const byId = new Map(list.map((x) => [x.id, x]));
      const detailById = new Map<string, ScheduledTaskPlan>();
      details.forEach((d, i) => { if (d.status === "fulfilled" && d.value) detailById.set(SCHEDULE_META[i].id, d.value); });
      const merged: ScheduledTaskView[] = SCHEDULE_META.map((m) => {
        const row = byId.get(m.id);
        const detail = detailById.get(m.id);
        return {
          id: m.id,
          name: row?.name || m.name,
          enabled: row?.enabled ?? detail?.enabled ?? false,
          schedule: row?.schedule || m.schedule,
          intervalMinutes: row?.intervalMinutes ?? detail?.intervalMinutes ?? m.defaultInterval,
        };
      });
      for (const row of list) if (!merged.some((m) => m.id === row.id)) merged.push(row);
      setTasks(merged);
      setDrafts(Object.fromEntries(merged.map((r) => [r.id, { enabled: r.enabled, interval: r.intervalMinutes === undefined ? "" : String(r.intervalMinutes) }])));
    } catch (e) {
      handleAdminError(e, '无法获取作业列表');
      setError(e instanceof Error ? e.message : '无法获取作业列表');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => { void load(""); }, []);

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

  function updateDraft(id: string, patch: Partial<TaskDraft>) {
    setDrafts((prev) => ({ ...prev, [id]: { ...(prev[id] || { enabled: false, interval: "" }), ...patch } }));
  }

  async function saveTask(task: ScheduledTaskView) {
    const draft = drafts[task.id];
    if (!draft) return;
    const meta = SCHEDULE_META.find((m) => m.id === task.id);
    let intervalMinutes: number | undefined;
    if (meta && meta.minInterval !== undefined) {
      const raw = draft.interval.trim();
      if (!raw) { toast('请填写间隔分钟数'); return; }
      const n = Number(raw);
      if (!Number.isInteger(n) || n < meta.minInterval) { toast('间隔须为不小于 ' + meta.minInterval + ' 的整数分钟'); return; }
      intervalMinutes = n;
    }
    setBusyId(task.id);
    try {
      const body = { enabled: draft.enabled, ...(intervalMinutes !== undefined ? { intervalMinutes } : {}) };
      const res = await endpoints.updateScheduledTask(task.id, body);
      toast('计划「' + task.name + '」已保存');
      setDrafts((prev) => ({ ...prev, [task.id]: { enabled: res?.enabled ?? draft.enabled, interval: res?.intervalMinutes !== undefined ? String(res.intervalMinutes) : draft.interval } }));
      await load();
    } catch (e) {
      handleAdminError(e, '保存计划失败');
    } finally {
      setBusyId("");
    }
  }

  function openScrape() {
    setTargetText("");
    setCandidates([]);
    setScrapeOpen(true);
  }

  async function loadCandidates() {
    setLoadingCandidates(true);
    try {
      const res = await endpoints.search({ pageSize: 50 });
      setCandidates(res.items || []);
    } catch (e) {
      handleAdminError(e, '加载媒体条目失败');
    } finally {
      setLoadingCandidates(false);
    }
  }

  function appendTarget(id: string) {
    const ids = targetText.split(/[\s,，;；]+/).map((s) => s.trim()).filter(Boolean);
    if (ids.includes(id)) return;
    setTargetText([...ids, id].join("\n"));
  }

  async function submitScrape(e: FormEvent) {
    e.preventDefault();
    const targetIds = Array.from(new Set(targetText.split(/[\s,，;；]+/).map((s) => s.trim()).filter(Boolean)));
    if (targetIds.length === 0) { toast('请至少填写一个条目 ID'); return; }
    setScraping(true);
    try {
      const res = await endpoints.scrapeMetadata({ targetIds });
      toast('已刮削 ' + (res.metadataItems ?? res.items ?? targetIds.length) + ' 个条目的元数据');
      setScrapeOpen(false);
      await load();
    } catch (err) {
      handleAdminError(err, '定向刮削失败');
    } finally {
      setScraping(false);
    }
  }

  return (
    <div>
      <div className="bz-toolbar">
        <button className="btn btn-primary" type="button" disabled={!canAct || busy} onClick={() => void scanAll()}>
          <IRefresh width={16} height={16} />立即扫描全库
        </button>
        <button className="btn" type="button" disabled={!canAct || busy} onClick={openScrape}>立即刮削指定条目</button>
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
            <h2 id="tasks-title">调度计划<small>三项真实计划，可启停与调整间隔</small></h2>
            {tasks.length === 0 ? (
              <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>暂无调度计划。</p>
            ) : (
              <div className="bz-table-wrap">
                <table className="bz-table">
                  <thead><tr><th>计划</th><th>触发方式</th><th>间隔（分钟）</th><th>状态</th><th>操作</th></tr></thead>
                  <tbody>
                    {tasks.map((t) => {
                      const draft = drafts[t.id] || { enabled: t.enabled, interval: t.intervalMinutes === undefined ? "" : String(t.intervalMinutes) };
                      const meta = SCHEDULE_META.find((m) => m.id === t.id);
                      return (
                        <tr key={t.id}>
                          <td><strong>{t.name}</strong><div className="field-hint">{t.id}</div></td>
                          <td>{t.schedule}</td>
                          <td>
                            {meta && meta.minInterval !== undefined ? (
                              <input className="bz-input sched-interval-input" type="number" min={meta.minInterval} step={1} inputMode="numeric" aria-label={t.name + "间隔分钟"} value={draft.interval} disabled={!canAct || busyId === t.id} onChange={(e) => updateDraft(t.id, { interval: e.target.value })} />
                            ) : '—'}
                          </td>
                          <td>
                            <label className="plugin-toggle"><input type="checkbox" checked={draft.enabled} disabled={!canAct || busyId === t.id} onChange={(e) => updateDraft(t.id, { enabled: e.target.checked })} /><span>{draft.enabled ? "已启用" : "已停用"}</span></label>
                          </td>
                          <td>
                            <button className="bz-mini-btn" type="button" disabled={!canAct || busyId === t.id} onClick={() => void saveTask(t)}>{busyId === t.id ? "保存中…" : "保存"}</button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </section>
        </>
      )}

      {scrapeOpen ? (
        <Modal title="立即刮削指定条目" onClose={() => setScrapeOpen(false)}>
          <form className="modal-form" onSubmit={(e) => void submitScrape(e)}>
            <label><span>条目 ID 列表</span><textarea className="bz-input scrape-targets" rows={5} value={targetText} placeholder="每行一个条目 ID，也支持逗号或空格分隔" onChange={(e) => setTargetText(e.target.value)} /></label>
            <p className="field-hint">按 targetIds 定向刷新元数据；留空候选也可直接输入条目 ID。</p>
            <div className="diag-bar">
              <button className="bz-mini-btn" type="button" disabled={loadingCandidates} onClick={() => void loadCandidates()}>{loadingCandidates ? "加载中…" : "载入最近媒体条目"}</button>
              <button className="bz-mini-btn" type="button" disabled={!targetText} onClick={() => setTargetText("")}>清空</button>
            </div>
            {candidates.length > 0 ? (
              <div className="scrape-picker">
                {candidates.map((item) => (
                  <div className="scrape-item" key={item.id}>
                    <span title={item.name}>{item.name || item.id}<small className="field-hint"> · {item.id.slice(0, 12)}</small></span>
                    <button className="bz-mini-btn" type="button" onClick={() => appendTarget(item.id)}>添加</button>
                  </div>
                ))}
              </div>
            ) : null}
            <div className="modal-actions">
              <button className="btn" type="button" onClick={() => setScrapeOpen(false)}>取消</button>
              <button className="btn btn-primary" type="submit" disabled={scraping || !canAct}>{scraping ? "提交中…" : "开始刮削"}</button>
            </div>
          </form>
        </Modal>
      ) : null}
    </div>
  );
}
