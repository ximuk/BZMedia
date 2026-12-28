import { useCallback, useEffect, useRef, useState } from 'react';
import type Hls from 'hls.js';
import { ApiError, clearSession, formatDuration, getToken, mediaUrl } from '../api';
import { ErrorState } from '../components/StateBox';
import { endpoints } from '../endpoints';
import { navigate, parseRoute, useRoute } from '../router';
import type { ItemDto, SubtitleTrack, TranscodeProfile } from '../types';

const link = (path: string) => (e: React.MouseEvent<HTMLAnchorElement>) => { e.preventDefault(); navigate(path); };
const notify = (text: string) => window.dispatchEvent(new CustomEvent('bz-toast', { detail: text }));

const COMPAT_OPTIONS: { profile: TranscodeProfile; label: string; hint: string }[] = [
  { profile: 'remux', label: '原画兼容', hint: 'remux' },
  { profile: 'audio', label: '音频兼容', hint: 'audio' },
  { profile: 'h264', label: '通用兼容', hint: 'h264' },
];

const withAuth = (url: string) => {
  const token = getToken();
  if (!token || url.includes('api_key=')) return url;
  return `${url}${url.includes('?') ? '&' : '?'}api_key=${encodeURIComponent(token)}`;
};

// Safari 原生 HLS 无法自定义请求头；将播放列表中的相对分片改写为带 api_key 的绝对地址。
const buildNativePlaylist = async (playlistUrl: string): Promise<string> => {
  const headers: Record<string, string> = {};
  const token = getToken();
  if (token) headers['X-Emby-Token'] = token;
  const res = await fetch(playlistUrl, { headers });
  if (!res.ok) throw new Error('playlist unavailable');
  const base = new URL(playlistUrl, window.location.href).href;
  const text = await res.text();
  const rewritten = text.split(/\r?\n/).map((line) => {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) return line;
    return withAuth(new URL(trimmed, base).href);
  }).join('\n');
  return URL.createObjectURL(new Blob([rewritten], { type: 'application/vnd.apple.mpegurl' }));
};

export default function PlayerView() {
  const { params } = parseRoute(useRoute());
  const id = params.itemId || '';
  const [item, setItem] = useState<ItemDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [played, setPlayed] = useState(0);
  const [subtitleTracks, setSubtitleTracks] = useState<SubtitleTrack[]>([]);
  const [subtitleIndex, setSubtitleIndex] = useState<number | null>(null);
  const [transcodeAvailable, setTranscodeAvailable] = useState(false);
  const [compatProfile, setCompatProfile] = useState<TranscodeProfile | null>(null);
  const [compatMenuOpen, setCompatMenuOpen] = useState(false);
  const [compatBusy, setCompatBusy] = useState(false);
  const videoRef = useRef<HTMLVideoElement>(null);
  const positionRef = useRef(0);
  const startRef = useRef(0);
  const hlsRef = useRef<Hls | null>(null);
  const nativePlaylistRef = useRef<string | null>(null);
  const sessionRef = useRef<string | null>(null);
  const aliveRef = useRef(true);

  const clearNativePlaylist = useCallback(() => {
    const url = nativePlaylistRef.current;
    nativePlaylistRef.current = null;
    if (url) URL.revokeObjectURL(url);
  }, []);

  const destroyHls = useCallback(() => {
    const hls = hlsRef.current;
    hlsRef.current = null;
    clearNativePlaylist();
    if (hls) { try { hls.destroy(); } catch { /* 忽略销毁异常 */ } }
  }, [clearNativePlaylist]);

  const stopSession = useCallback(async (session?: string | null) => {
    const sid = session === undefined ? sessionRef.current : session;
    if (session === undefined) sessionRef.current = null;
    if (!sid) return;
    try { await endpoints.stopTranscode(sid); } catch { /* 静默降级，不影响播放 */ }
  }, []);

  useEffect(() => {
    let alive = true;
    aliveRef.current = true;
    setLoading(true);
    setError('');
    setSubtitleTracks([]);
    setSubtitleIndex(null);
    setTranscodeAvailable(false);
    setCompatProfile(null);
    setCompatMenuOpen(false);
    setCompatBusy(false);
    destroyHls();
    void stopSession();
    Promise.allSettled([
      endpoints.item(id),
      endpoints.subtitles(id),
      endpoints.transcodeStatus(),
    ]).then(([itemRes, subRes, statusRes]) => {
      if (!alive) return;
      if (itemRes.status === 'fulfilled') {
        const res = itemRes.value;
        setItem(res);
        const ticks = res.playbackProgress?.positionTicks || res.positionTicks || 0;
        startRef.current = ticks > 0 ? Math.round(ticks / 10000000) : 0;
        positionRef.current = startRef.current;
      } else {
        const e = itemRes.reason;
        if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
        setError(e instanceof ApiError ? e.message : '无法加载播放信息');
      }
      if (subRes.status === 'fulfilled' && Array.isArray(subRes.value)) {
        const tracks = subRes.value.filter((t): t is SubtitleTrack => Boolean(t) && typeof t.index === 'number' && Number.isFinite(t.index));
        setSubtitleTracks(tracks);
        setSubtitleIndex(tracks.length > 0 ? tracks[0].index : null);
      }
      if (statusRes.status === 'fulfilled' && statusRes.value?.available === true) {
        setTranscodeAvailable(true);
      }
    }).finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; };
  }, [id, destroyHls, stopSession]);

  useEffect(() => {
    const release = () => {
      const sid = sessionRef.current;
      sessionRef.current = null;
      destroyHls();
      if (!sid) return;
      const token = getToken();
      try {
        void fetch('/api/v1/transcode/' + encodeURIComponent(sid), {
          method: 'DELETE',
          keepalive: true,
          headers: token ? { 'X-Emby-Token': token } : undefined,
        }).catch(() => {});
      } catch { /* 静默 */ }
    };
    window.addEventListener('pagehide', release);
    return () => { window.removeEventListener('pagehide', release); release(); };
  }, [destroyHls]);

  useEffect(() => {
    if (!item) return;
    const video = videoRef.current;
    if (!video) return;
    destroyHls();
    if (video.getAttribute('src') !== item.streamUrl) { video.src = item.streamUrl; video.load(); }
    setCompatProfile(null);
    setCompatMenuOpen(false);
  }, [item, destroyHls]);

  const subtitleSrc = (track: SubtitleTrack) =>
    mediaUrl(track.url || `/api/v1/items/${encodeURIComponent(id)}/subtitles/${track.index}`);

  const syncTextTracks = useCallback(() => {
    const video = videoRef.current;
    if (!video?.textTracks) return;
    for (let i = 0; i < video.textTracks.length; i += 1) {
      video.textTracks[i].mode = subtitleTracks[i]?.index === subtitleIndex ? 'showing' : 'disabled';
    }
  }, [subtitleTracks, subtitleIndex]);

  useEffect(() => { syncTextTracks(); }, [syncTextTracks, compatProfile]);

  useEffect(() => {
    if (!item) return;
    const report = async (isPaused: boolean) => {
      const seconds = Math.round(positionRef.current);
      try {
        await endpoints.progress(item.id, seconds * 10000000, isPaused);
      } catch (e) {
        if (e instanceof ApiError && e.status === 401) { clearSession(); navigate('/login'); return; }
        notify(e instanceof ApiError ? '进度上报失败：' + e.message : '进度上报失败，播放不受影响');
      }
    };
    const timer = window.setInterval(() => {
      const video = videoRef.current;
      if (video && !video.paused && !video.ended) {
        positionRef.current = video.currentTime;
        setPlayed(video.currentTime);
        void report(false);
      }
    }, 10000);
    return () => {
      window.clearInterval(timer);
      const video = videoRef.current;
      if (video) positionRef.current = video.currentTime;
      if (positionRef.current > 0) void report(true);
    };
  }, [item]);

  const switchToDirect = useCallback(async () => {
    destroyHls();
    await stopSession();
    const video = videoRef.current;
    if (video && item) { video.src = item.streamUrl; video.load(); }
    setCompatProfile(null);
    setCompatMenuOpen(false);
    syncTextTracks();
  }, [destroyHls, stopSession, item, syncTextTracks]);

  const startCompat = useCallback(async (profile: TranscodeProfile) => {
    if (!item || compatBusy) return;
    setCompatBusy(true);
    setCompatMenuOpen(false);
    destroyHls();
    await stopSession();
    const video = videoRef.current;
    if (!video || !aliveRef.current) { setCompatBusy(false); return; }
    try {
      const res = await endpoints.startTranscode(item.id, profile);
      const discard = () => { void endpoints.stopTranscode(res.session_id).catch(() => {}); };
      if (!aliveRef.current || videoRef.current !== video) { discard(); return; }
      sessionRef.current = res.session_id;
      const url = withAuth(res.playlist_url);
      if (video.canPlayType('application/vnd.apple.mpegurl')) {
        const blobUrl = await buildNativePlaylist(url);
        if (!aliveRef.current || videoRef.current !== video) { URL.revokeObjectURL(blobUrl); discard(); return; }
        nativePlaylistRef.current = blobUrl;
        video.src = blobUrl;
        video.load();
      } else {
        const { default: HlsCtor } = await import('hls.js');
        if (!HlsCtor.isSupported()) throw new Error('hls unsupported');
        if (!aliveRef.current || videoRef.current !== video) { discard(); return; }
        const hls = new HlsCtor({
          enableWorker: true,
          xhrSetup: (xhr) => {
            const token = getToken();
            if (token) xhr.setRequestHeader('X-Emby-Token', token);
          },
        });
        hlsRef.current = hls;
        hls.on(HlsCtor.Events.ERROR, (_evt, data) => {
          if (data?.fatal) { destroyHls(); void switchToDirect(); }
        });
        hls.loadSource(url);
        hls.attachMedia(video);
      }
      setCompatProfile(res.profile || profile);
      syncTextTracks();
    } catch {
      destroyHls();
      await stopSession();
      if (video && item) { video.src = item.streamUrl; video.load(); }
      setCompatProfile(null);
    } finally {
      if (aliveRef.current) setCompatBusy(false);
    }
  }, [item, compatBusy, destroyHls, stopSession, switchToDirect, syncTextTracks]);

  if (loading) {
    return <section className='page' role='status'>正在加载播放器…</section>;
  }
  if (error || !item) {
    return <section className='page'><ErrorState title='无法打开播放器' desc={error || '媒体条目不存在'} onRetry={() => navigate('/item/' + id)} actions={<a className='btn btn-secondary' href={'#/item/' + id} onClick={link('/item/' + id)}>返回详情</a>} /></section>;
  }

  const activeLabel = COMPAT_OPTIONS.find((o) => o.profile === compatProfile)?.label || compatProfile;
  return (
    <div className='player-stage' role='dialog' aria-label={item.name + ' 播放器'}>
      <a className='btn btn-secondary player-back' href={'#/item/' + item.id} onClick={link('/item/' + item.id)}>← 返回详情</a>
      <video
        ref={videoRef}
        className='player-video'
        controls
        playsInline
        aria-label={item.name}
        onLoadedMetadata={(e) => {
          const video = e.currentTarget;
          if (startRef.current > 0 && (!Number.isFinite(video.duration) || startRef.current < video.duration - 5)) {
            video.currentTime = startRef.current;
          }
          syncTextTracks();
        }}
        onTimeUpdate={(e) => { positionRef.current = e.currentTarget.currentTime; setPlayed(e.currentTarget.currentTime); }}
      >
        {subtitleTracks.map((track) => (
          <track
            key={`${track.index}-${subtitleSrc(track)}`}
            kind='subtitles'
            label={track.label || `字幕 ${track.index + 1}`}
            srcLang={track.language || undefined}
            src={subtitleSrc(track)}
            default={subtitleIndex === track.index}
          />
        ))}
      </video>
      <div className='player-bottom'>
        <div className='player-tools'>
          {subtitleTracks.length > 0 && (
            <label className='player-control'>
              <span className='player-label'>字幕</span>
              <select
                className='player-select'
                aria-label='字幕轨道'
                value={subtitleIndex === null ? '' : String(subtitleIndex)}
                onChange={(e) => setSubtitleIndex(e.target.value === '' ? null : Number(e.target.value))}
              >
                <option value=''>关闭</option>
                {subtitleTracks.map((track) => (
                  <option key={track.index} value={String(track.index)}>
                    {track.label || `字幕 ${track.index + 1}`}{track.language ? ` (${track.language})` : ''}
                  </option>
                ))}
              </select>
            </label>
          )}
          {transcodeAvailable && (
            <div className='player-compat-wrap'>
              <button
                type='button'
                className='player-control'
                aria-pressed={compatProfile !== null}
                aria-expanded={compatMenuOpen}
                aria-busy={compatBusy}
                disabled={compatBusy}
                onClick={() => setCompatMenuOpen((v) => !v)}
              >
                {compatProfile ? `兼容播放 · ${activeLabel}` : '兼容播放'}
              </button>
              {compatMenuOpen && (
                <div className='player-menu' role='menu' aria-label='兼容播放档位'>
                  {compatProfile && (
                    <button type='button' className='player-menu-btn' role='menuitem' onClick={() => void switchToDirect()}>
                      <span>直连播放</span><span className='player-menu-hint'>原始</span>
                    </button>
                  )}
                  {COMPAT_OPTIONS.map((opt) => (
                    <button
                      key={opt.profile}
                      type='button'
                      className='player-menu-btn'
                      role='menuitem'
                      aria-current={compatProfile === opt.profile ? 'true' : undefined}
                      disabled={compatBusy}
                      onClick={() => void startCompat(opt.profile)}
                    >
                      <span>{opt.label}</span><span className='player-menu-hint'>{opt.hint}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
        <span className='player-meta'>{item.name} · 已播放 {formatDuration(Math.round(played * 1000))}</span>
      </div>
    </div>
  );
}
