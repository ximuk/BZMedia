import { useEffect, useState } from 'react';
import { formatBytes, formatDate, formatDuration, kindLabel } from '../../api';
import { endpoints } from '../../endpoints';
import { IRefresh } from '../../icons';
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
    { label: '可见媒体库', value: s.libraries, sub: '按账号分配' },
    { label: '电影', value: s.movies, sub: '已索引电影条目' },
    { label: '剧集', value: s.episodes, sub: '已索引剧集条目' },
    { label: '条目', value: s.items, sub: '电影与剧集合计' },
    { label: '本地账号', value: s.users, sub: '本地用户数量' },
    { label: '历史上限', value: s.max_scan_history, sub: '扫描 ' + s.max_scan_history + ' · 播放 ' + s.max_playback_history },
  ];
  const nowPlaying: PlaybackRecord[] = data.now_playing || [];
  const activity = data.activity || [];

  return (
    <div>
      <div className="admin-hero surface">
        <div>
          <div className="admin-kicker">服务状态 · {data.server.online ? '在线' : '离线'} · v{data.server.version}</div>
          <h2>{data.server.name} 本地媒体索引</h2>
          <p>监听地址 {data.server.address} · 已运行 {formatDuration(data.server.uptime_ms)} · 已索引 {data.health.item_count} 个条目（{data.health.ok ? '健康' : '异常'}）。</p>
        </div>
        <button className="btn btn-secondary" type="button" disabled={loading} onClick={() => void load()}>
          <IRefresh width={16} height={16} />刷新
        </button>
      </div>

      <div className="kpi-grid">
        {kpis.map((k) => (
          <div className="surface kpi-card" key={k.label}>
            <span className="kpi-label">{k.label}</span>
            <strong className="kpi-value">{k.value}</strong>
            <span className="kpi-sub">{k.sub}</span>
          </div>
        ))}
      </div>

      <div className="admin-columns">
        <div>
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

          <section className="surface panel" aria-labelledby="dash-act-title">
            <h2 id="dash-act-title">最近播放与活跃状况<small>当前账号</small></h2>
            {activity.length === 0 && nowPlaying.length === 0 ? (
              <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>暂无扫描或播放活动记录。</p>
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
        </div>

        <section className="surface panel" aria-labelledby="dash-lib-title">
          <h2 id="dash-lib-title">当前账号媒体库<small>{visibleLibraries.length} 个</small></h2>
          {visibleLibraries.length > 0 ? (
            <div className="activity-list">
              {visibleLibraries.map((lib) => (
                <ActivityRow
                  key={lib.id}
                  title={lib.name}
                  meta={kindLabel(lib.kind) + ' · ' + lib.itemCount + ' 个条目'}
                />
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
