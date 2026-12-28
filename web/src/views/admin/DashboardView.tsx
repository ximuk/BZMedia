import { useEffect, useState } from 'react';
import { formatBytes, formatDate, formatDuration, kindLabel } from '../../api';
import { endpoints } from '../../endpoints';
import { IPlay, IRefresh } from '../../icons';
import { navigate } from '../../router';
import type { Dashboard, PlaybackRecord, ViewDto } from '../../types';
import { handleAdminError } from './AdminLayout';

function activityKind(kind: string): string {
  if (kind === 'scan') return '扫描';
  if (kind === 'playback') return '播放';
  if (kind === 'user') return '账号';
  if (kind === 'library') return '媒体库';
  return '事件';
}

function playbackAction(action: string): string {
  if (action === 'started') return '开始播放';
  if (action === 'progress') return '播放进度';
  return '停止播放';
}

function pct(used: number | null, total: number | null): number {
  if (used == null || !total || total <= 0) return 0;
  return Math.max(0, Math.min(100, (used / total) * 100));
}

function ResourceRow({ label, value, ratio }: { label: string; value: string; ratio: number }) {
  return (
    <div className="resource-item">
      <div className="resource-meta"><span>{label}</span><span>{value}</span></div>
      <div className="resource-bar"><span style={{ width: ratio + '%' }} /></div>
    </div>
  );
}

function ActivityRow({ title, meta }: { title: string; meta: string }) {
  return (
    <div className="activity-row">
      <span>{title}</span>
      <small>{meta}</small>
    </div>
  );
}

function PlayCard({ rec }: { rec: PlaybackRecord }) {
  return (
    <div className="lux-play-card">
      <div className="lux-play-art"><IPlay width={18} height={18} /></div>
      <div className="lux-play-body">
        <strong>{rec.item_name}</strong>
        <span>{rec.user_name} · {playbackAction(rec.action)}</span>
        <div className="lux-play-progress">
          <span style={{ width: Math.max(2, Math.min(100, pct(rec.position_ticks / 10000, 10000 * 60 * 120))) + '%' }} />
        </div>
        <small>{formatDuration((rec.position_ticks || 0) / 10000)} · {formatDate(rec.at)}</small>
      </div>
    </div>
  );
}

export default function DashboardView() {
  const [data, setData] = useState<Dashboard | null>(null);
  const [visibleLibraries, setVisibleLibraries] = useState<ViewDto[]>([]);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);

  async function load() {
    setLoading(true);
    setError('');
    try {
      const [dashboard, libs] = await Promise.all([endpoints.dashboard(), endpoints.libraries()]);
      setData(dashboard);
      setVisibleLibraries(libs.items || []);
    } catch (e) {
      handleAdminError(e, '无法获取管理概览');
      setError(e instanceof Error ? e.message : '无法获取管理概览');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => { void load(); }, []);

  if (error) {
    return (
      <div className="state-box" role="alert">
        <h3>无法获取管理概览</h3>
        <p>{error}</p>
        <div className="state-actions">
          <button className="btn btn-primary" type="button" onClick={() => void load()}>重新加载</button>
          <button className="btn btn-secondary" type="button" onClick={() => navigate('/')}>返回首页</button>
        </div>
      </div>
    );
  }

  if (!data) {
    return <div className="state-box"><p>{loading ? '正在加载服务概览…' : '暂无数据'}</p></div>;
  }

  const s = data.stats;
  const r = data.resources;
  const kpis = [
    { label: '可见媒体库', value: s.libraries },
    { label: '电影数量', value: s.movies },
    { label: '剧集数量', value: s.episodes },
    { label: '条目总数', value: s.items },
    { label: '用户数量', value: s.users },
    { label: '扫描历史上限', value: s.max_scan_history },
  ];
  const nowPlaying: PlaybackRecord[] = data.now_playing || [];
  const activity = data.activity || [];

  return (
    <div className="lux-dash">
      <div className="lux-server-bar">
        <div className="lux-server-name">
          <h2>{data.server.name}</h2>
          <span className={'lux-status' + (data.server.online ? ' on' : '')}>{data.server.online ? '在线' : '离线'}</span>
        </div>
        <div className="lux-server-meta">
          <span>版本：v{data.server.version}</span>
          <span>运行时长：{formatDuration(data.server.uptime_ms)}</span>
          <span>索引条目：{data.health.item_count}</span>
        </div>
        <button className="bz-mini-btn" type="button" disabled={loading} onClick={() => void load()}>
          <IRefresh width={14} height={14} /> 刷新
        </button>
      </div>

      <div className="lux-kpi-row">
        {kpis.map((k) => (
          <div className="lux-kpi" key={k.label}>
            <span>{k.label}</span>
            <strong>{k.value}</strong>
          </div>
        ))}
      </div>

      <section className="lux-section" aria-labelledby="dash-now-title">
        <div className="lux-section-head">
          <div><h3 id="dash-now-title">正在播放</h3><p>实时查看每个账户的播放状态与直放链路。</p></div>
          <span>{nowPlaying.length} 个会话</span>
        </div>
        {nowPlaying.length > 0 ? (
          <div className="lux-play-grid">{nowPlaying.map((p) => <PlayCard key={p.id} rec={p} />)}</div>
        ) : (
          <p className="lux-empty">暂无正在播放的会话。</p>
        )}
      </section>

      <section className="lux-section" aria-labelledby="dash-act-title">
        <div className="lux-section-head">
          <div><h3 id="dash-act-title">活跃状况</h3><p>开始播放、暂停和停止播放会按时间更新。</p></div>
          <span>最近 {activity.length} 条</span>
        </div>
        {activity.length === 0 ? (
          <p className="lux-empty">暂无扫描或播放活动记录。</p>
        ) : (
          <div className="activity-list">
            {activity.map((a, i) => (
              <ActivityRow key={'a' + i} title={a.text} meta={activityKind(a.kind) + ' · ' + formatDate(a.at) + (a.ok === false ? ' · 失败' : '')} />
            ))}
            {nowPlaying.map((p) => (
              <ActivityRow
                key={'p' + p.id}
                title={p.user_name + ' · ' + playbackAction(p.action) + ' · ' + p.item_name}
                meta={'最近播放 · ' + formatDate(p.at) + ' · 进度 ' + formatDuration((p.position_ticks || 0) / 10000)}
              />
            ))}
          </div>
        )}
      </section>

      <div className="admin-columns lux-subcols">
        <section className="surface panel" aria-labelledby="dash-res-title">
          <h2 id="dash-res-title">资源占用<small>主机实时采样</small></h2>
          <div className="resource-row">
            <ResourceRow
              label="CPU"
              value={r.cpu_percent == null ? '不可用' : r.cpu_percent.toFixed(1) + '%'}
              ratio={r.cpu_percent == null ? 0 : Math.max(0, Math.min(100, r.cpu_percent))}
            />
            <ResourceRow
              label="内存"
              value={r.memory_used_bytes == null ? '不可用' : formatBytes(r.memory_used_bytes) + ' / ' + formatBytes(r.memory_total_bytes ?? undefined)}
              ratio={pct(r.memory_used_bytes, r.memory_total_bytes)}
            />
            <ResourceRow
              label="磁盘"
              value={r.disk_used_bytes == null ? '不可用' : formatBytes(r.disk_used_bytes) + ' / ' + formatBytes(r.disk_total_bytes ?? undefined)}
              ratio={pct(r.disk_used_bytes, r.disk_total_bytes)}
            />
          </div>
        </section>
        <section className="surface panel" aria-labelledby="dash-lib-title">
          <h2 id="dash-lib-title">当前账号媒体库<small>{visibleLibraries.length} 个</small></h2>
          {visibleLibraries.length > 0 ? (
            <div className="activity-list">
              {visibleLibraries.map((lib) => (
                <ActivityRow key={lib.id} title={lib.name} meta={kindLabel(lib.kind) + ' · ' + lib.itemCount + ' 个条目'} />
              ))}
            </div>
          ) : (
            <div>
              <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: '0 0 var(--space-4)' }}>
                当前账号还没有可见媒体库。请前往管理端「媒体库管理」添加本地目录，或联系管理员分配可见媒体库。
              </p>
              <button className="btn btn-secondary" type="button" onClick={() => navigate('/admin/libraries')}>前往媒体库管理</button>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
