import { useEffect, useState } from 'react';
import { formatBytes, formatDuration } from '../../api';
import { endpoints } from '../../endpoints';
import { IRefresh } from '../../icons';
import type { HealthProbe, SettingsDto } from '../../types';
import { currentAdmin, handleAdminError, toast } from './AdminLayout';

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

export default function SettingsView() {
  const [settings, setSettings] = useState<SettingsDto | null>(null);
  const [health, setHealth] = useState<HealthProbe | null>(null);
  const [serverName, setServerName] = useState('');
  const [scanExtensions, setScanExtensions] = useState('');
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [scraping, setScraping] = useState(false);
  const [scrapeResult, setScrapeResult] = useState('');
  const [localNfo, setLocalNfo] = useState(true);
  const [tmdbEnabled, setTmdbEnabled] = useState(false);
  const [tmdbApiKey, setTmdbApiKey] = useState('');
  const [tmdbKeySaving, setTmdbKeySaving] = useState(false);
  const [error, setError] = useState('');
  const canAct = currentAdmin()?.isAdministrator === true;

  async function load() {
    setLoading(true);
    setError('');
    try {
      const [s, h] = await Promise.all([endpoints.settings(), endpoints.healthProbe()]);
      setSettings(s);
      setHealth(h);
      setServerName(s.serverName || '');
      setScanExtensions((s.scanExtensions || []).join(', '));
      setLocalNfo(!!s.metadataLocalNfo);
      setTmdbEnabled(!!s.metadataTmdbEnabled);
      setTmdbApiKey('');
    } catch (e) {
      handleAdminError(e, '无法获取服务器设置');
      setError(e instanceof Error ? e.message : '无法获取服务器设置');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => { void load(); }, []);

  async function save() {
    setSaving(true);
    try {
      const extensions = scanExtensions
        .split(/[,，]/)
        .map((x) => x.trim().replace(/^\./, '').toLowerCase())
        .filter(Boolean);
      const res = await endpoints.patchSettings({
        serverName: serverName.trim() || 'BZMedia',
        scanExtensions: extensions,
        metadataLocalNfo: localNfo,
        metadataTmdbEnabled: tmdbEnabled,
        ...(tmdbApiKey.trim() ? { metadataTmdbApiKey: tmdbApiKey.trim() } : {}),
      });
      setSettings(res);
      setServerName(res.serverName);
      setScanExtensions((res.scanExtensions || []).join(', '));
      setLocalNfo(!!res.metadataLocalNfo);
      setTmdbEnabled(!!res.metadataTmdbEnabled);
      setTmdbApiKey('');
      toast('服务器设置已保存');
    } catch (e) {
      handleAdminError(e, '保存服务器设置失败');
    } finally {
      setSaving(false);
    }
  }

  async function saveTmdbKey(value?: string) {
    setTmdbKeySaving(true);
    try {
      const key = (value ?? tmdbApiKey).trim();
      const res = await endpoints.patchSettings({ metadataTmdbApiKey: key });
      setSettings(res);
      setTmdbEnabled(!!res.metadataTmdbEnabled);
      setTmdbApiKey('');
      toast(key ? 'TMDB API Key 已保存' : 'TMDB API Key 已清除');
    } catch (e) {
      handleAdminError(e, '保存 TMDB API Key 失败');
    } finally {
      setTmdbKeySaving(false);
    }
  }

  async function scrape() {
    setScraping(true);
    setScrapeResult('');
    try {
      const res = await endpoints.scrapeMetadata({ force: false });
      setScrapeResult(`已扫描 ${res.items} 个条目，命中元数据 ${res.metadataItems} 个（来源：${res.providers.join('、') || '无'}）`);
      await load();
    } catch (e) {
      handleAdminError(e, '刮削元数据失败');
    } finally {
      setScraping(false);
    }
  }

  return (
    <div>
      <div className="bz-toolbar">
        <button className="btn btn-secondary" type="button" disabled={loading} onClick={() => void load()}>
          <IRefresh width={16} height={16} />刷新设置
        </button>
      </div>

      {!canAct ? <div className="notice" role="alert"><strong>权限不足</strong><span>仅管理员可查看与修改服务器设置。</span></div> : null}

      {error ? (
        <div className="state-box" role="alert">
          <h3>无法获取服务器设置</h3>
          <p>{error}</p>
          <div className="state-actions"><button className="btn btn-primary" type="button" onClick={() => void load()}>重新加载</button></div>
        </div>
      ) : !settings ? (
        <div className="state-box"><p>{loading ? '正在加载服务器设置…' : '暂无数据'}</p></div>
      ) : (
        <div className="admin-columns">
          <div>
            <section className="surface panel" aria-labelledby="set-info-title">
              <h2 id="set-info-title">服务器信息</h2>
              <div className="bz-table-wrap">
                <table className="bz-table">
                  <tbody>
                    <tr><th>服务名</th><td>{settings.serverName}</td></tr>
                    <tr><th>监听地址</th><td>{settings.host}:{settings.port}</td></tr>
                    <tr><th>数据目录</th><td style={{ wordBreak: 'break-all' }}>{settings.dataDir}</td></tr>
                    <tr><th>历史上限</th><td>扫描 {settings.maxScanHistory} 条 · 播放 {settings.maxPlaybackHistory} 条</td></tr>
                    <tr><th>扫描扩展名</th><td>{(settings.scanExtensions || []).join(', ') || '—'}</td></tr>
                  </tbody>
                </table>
              </div>
            </section>

            <section className="surface panel" aria-labelledby="set-form-title">
              <h2 id="set-form-title">修改设置</h2>
              <div className="modal-form">
                <label>服务名
                  <input className="bz-input" type="text" value={serverName} onChange={(e) => setServerName(e.target.value)} disabled={!canAct} placeholder="BZMedia" />
                </label>
                <label>扫描扩展名（逗号分隔，无需前导点）
                  <input className="bz-input" type="text" value={scanExtensions} onChange={(e) => setScanExtensions(e.target.value)} disabled={!canAct} placeholder="mp4, mkv, webm, avi" />
                </label>
                <div className="modal-actions" style={{ marginTop: 0 }}>
                  <button className="btn btn-primary" type="button" disabled={!canAct || saving} onClick={() => void save()}>{saving ? '保存中…' : '保存设置'}</button>
                </div>
              </div>
            </section>
          </div>

          <div>
            <section className="surface panel" aria-labelledby="set-meta-title">
              <h2 id="set-meta-title">元数据刮削</h2>
              <div className="modal-form">
                <label style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                  <input type="checkbox" checked={localNfo} disabled={!canAct} onChange={(e) => setLocalNfo(e.target.checked)} />
                  本地元数据（.nfo / .meta.json，零依赖）
                </label>
                <label style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                  <input type="checkbox" checked={tmdbEnabled} disabled={!canAct || !settings.metadataTmdbConfigured} onChange={(e) => setTmdbEnabled(e.target.checked)} />
                  TMDB 在线刮削（需先配置 API Key）
                </label>
                <label>TMDB API Key
                  <input className="bz-input" aria-label="TMDB API Key" type="password" autoComplete="off" value={tmdbApiKey} onChange={(e) => setTmdbApiKey(e.target.value)} disabled={!canAct || tmdbKeySaving} placeholder={settings.metadataTmdbConfigured ? '已配置；留空保存不改，输入新值可替换' : '粘贴 TMDB API Key'} />
                </label>
                <div className="modal-actions" style={{ marginTop: 0 }}>
                  <button className="btn btn-secondary" type="button" disabled={!canAct || tmdbKeySaving || !tmdbApiKey.trim()} onClick={() => void saveTmdbKey()}>{tmdbKeySaving ? '保存中…' : '保存密钥'}</button>
                  {settings.metadataTmdbConfigured ? (
                    <button className="btn btn-secondary" type="button" disabled={!canAct || tmdbKeySaving} onClick={() => void saveTmdbKey('')}>清除密钥</button>
                  ) : null}
                </div>
                <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>
                  密钥状态：{settings.metadataTmdbConfigured ? '已配置' : '未配置'}（仅保存在本机数据目录，不回传页面）· 保存后勾选上方开关并点「保存设置」，再「立即刮削元数据」生效。
                </p>
                <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>
                  当前数据源：{(settings.metadataProviders || []).join('、') || '无'} · 语言：{settings.metadataTmdbLanguage} · 本地优先，未命中再查 TMDB（缓存 30 天）
                </p>
                {scrapeResult ? <div className="notice" role="status">{scrapeResult}</div> : null}
                <div className="modal-actions" style={{ marginTop: 0 }}>
                  <button className="btn btn-primary" type="button" disabled={!canAct || scraping} onClick={() => void scrape()}>{scraping ? '刮削中…' : '立即刮削元数据'}</button>
                </div>
              </div>
            </section>

            <section className="surface panel" aria-labelledby="set-health-title">
              <h2 id="set-health-title">健康诊断</h2>
              {health ? (
                <div className="activity-list">
                  <div className="activity-row"><span>状态</span><small><span className={'bz-badge' + (health.ok ? '' : ' danger')}>{health.ok ? '正常' : '异常'}</span></small></div>
                  <div className="activity-row"><span>状态文件可读</span><small>{health.stateReadable ? '是' : '否'}</small></div>
                  <div className="activity-row"><span>已索引条目</span><small>{health.indexedItems}</small></div>
                  <div className="activity-row"><span>运行时长</span><small>{formatDuration(health.uptimeMs)}</small></div>
                  <div className="activity-row"><span>数据目录</span><small style={{ wordBreak: 'break-all' }}>{health.dataDir}</small></div>
                </div>
              ) : (
                <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>暂无健康诊断信息。</p>
              )}
            </section>

            <section className="surface panel" aria-labelledby="set-res-title">
              <h2 id="set-res-title">资源占用</h2>
              {health ? (
                <div className="resource-row">
                  <ResourceRow
                    label="CPU"
                    value={health.resources.cpu_percent == null ? '不可用' : health.resources.cpu_percent.toFixed(1) + '%'}
                    ratio={health.resources.cpu_percent == null ? 0 : Math.max(0, Math.min(100, health.resources.cpu_percent))}
                  />
                  <ResourceRow
                    label="内存"
                    value={health.resources.memory_used_bytes == null ? '不可用' : formatBytes(health.resources.memory_used_bytes) + ' / ' + formatBytes(health.resources.memory_total_bytes ?? undefined)}
                    ratio={pct(health.resources.memory_used_bytes, health.resources.memory_total_bytes)}
                  />
                  <ResourceRow
                    label="磁盘"
                    value={health.resources.disk_used_bytes == null ? '不可用' : formatBytes(health.resources.disk_used_bytes) + ' / ' + formatBytes(health.resources.disk_total_bytes ?? undefined)}
                    ratio={pct(health.resources.disk_used_bytes, health.resources.disk_total_bytes)}
                  />
                </div>
              ) : (
                <p style={{ color: 'var(--text-muted)', fontSize: 'var(--text-sm)', margin: 0 }}>暂无资源采样数据。</p>
              )}
            </section>
          </div>
        </div>
      )}
    </div>
  );
}
