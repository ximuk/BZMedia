import { useEffect, useState } from 'react';
import { ApiError, clearSession } from '../api';
import { endpoints } from '../endpoints';
import { IFolder, IRefresh } from '../icons';
import { navigate } from '../router';
import type { DirectoryBrowse } from '../types';

interface DirectoryPickerProps {
  open: boolean;
  initialPath?: string;
  onSelect: (path: string) => void;
  onClose: () => void;
}

export default function DirectoryPicker({ open, initialPath, onSelect, onClose }: DirectoryPickerProps) {
  const [pathInput, setPathInput] = useState(initialPath || '');
  const [data, setData] = useState<DirectoryBrowse | null>(null);
  const [selected, setSelected] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  async function browse(path?: string) {
    setLoading(true);
    setError('');
    try {
      const res = await endpoints.directoryBrowse(path);
      setData(res);
      setPathInput(res.path);
      setSelected(res.path);
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) {
        clearSession();
        navigate('/login');
        return;
      }
      setData(null);
      setError(e instanceof Error ? e.message : '无法读取目录');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    if (!open) return;
    const start = initialPath || '';
    setPathInput(start);
    setSelected(start);
    setError('');
    void browse(start);
  }, [open, initialPath]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose(); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div className="modal-backdrop" role="presentation" onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal-card" role="dialog" aria-modal="true" aria-labelledby="dir-picker-title">
        <h2 id="dir-picker-title">选择服务器目录</h2>
        <div className="modal-form">
          <form onSubmit={(e) => { e.preventDefault(); void browse(pathInput); }} style={{ display: 'flex', gap: 'var(--space-2)' }}>
            <input className="bz-input" type="text" value={pathInput} onChange={(e) => setPathInput(e.target.value)} placeholder="输入服务器绝对路径，留空表示服务工作目录" aria-label="当前路径" />
            <button className="btn btn-secondary" type="submit" disabled={loading}>进入</button>
            <button className="btn btn-ghost" type="button" disabled={loading || !data?.parent} onClick={() => { if (data?.parent) void browse(data.parent); }} title="返回上级目录">上级</button>
            <button className="btn btn-ghost" type="button" disabled={loading} onClick={() => void browse(data?.path || pathInput)} title="刷新目录"><IRefresh width={16} height={16} /></button>
          </form>
          {error ? <div className="notice notice-error" role="alert"><strong>读取失败</strong><span>{error}</span></div> : null}
          <div className="dir-list">
            {data && data.directories.length > 0 ? data.directories.map((d) => (
              <button
                key={d.path}
                type="button"
                className={'dir-item' + (selected === d.path ? ' selected' : '')}
                onClick={() => setSelected(d.path)}
                onDoubleClick={() => void browse(d.path)}
                title="单击选中，双击进入"
              >
                <IFolder width={16} height={16} />
                <span>{d.name}</span>
              </button>
            )) : (
              <div style={{ padding: 'var(--space-4)', color: 'var(--text-muted)', fontSize: 'var(--text-sm)' }}>
                {loading ? '正在读取目录…' : (error ? '暂无可显示的目录' : '此目录下没有子目录')}
              </div>
            )}
          </div>
          <span style={{ color: 'var(--text-dim)', fontSize: 'var(--text-xs)', wordBreak: 'break-all' }}>
            当前路径：{data ? data.path : (pathInput || '（服务工作目录）')}
          </span>
        </div>
        <div className="modal-actions">
          <button className="btn btn-ghost" type="button" onClick={onClose}>取消</button>
          <button className="btn btn-primary" type="button" disabled={loading || !selected} onClick={() => onSelect(selected)}>使用此路径</button>
        </div>
      </div>
    </div>
  );
}
