import { useEffect, useState } from 'react';
import { kindLabel } from '../../api';
import DirectoryPicker from '../../components/DirectoryPicker';
import { endpoints } from '../../endpoints';
import { IEdit, IPlus, IRefresh, ITrash } from '../../icons';
import { navigate } from '../../router';
import type { LibraryDto } from '../../types';
import { currentAdmin, handleAdminError, toast } from './AdminLayout';

interface LibraryForm {
  id: string | null;
  name: string;
  kind: string;
  paths: string[];
}

const KINDS = [
  { value: 'movie', label: '电影 (movie)' },
  { value: 'tv', label: '剧集 (tv)' },
  { value: 'mixed', label: '混合 (mixed)' },
  { value: 'homevideo', label: '家庭视频 (homevideo)' },
];

const EMPTY_FORM: LibraryForm = { id: null, name: '', kind: 'movie', paths: [''] };

export default function LibrariesView() {
  const [libraries, setLibraries] = useState<LibraryDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [form, setForm] = useState<LibraryForm | null>(null);
  const [saving, setSaving] = useState(false);
  const [pickerIndex, setPickerIndex] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const canAct = currentAdmin()?.isAdministrator === true;

  async function load() {
    setLoading(true);
    setError('');
    try {
      const res = await endpoints.adminLibraries({ pageSize: 500 });
      setLibraries(res.items || []);
    } catch (e) {
      handleAdminError(e, '无法获取媒体库列表');
      setError(e instanceof Error ? e.message : '无法获取媒体库列表');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => { void load(); }, []);

  async function save() {
    if (!form) return;
    const name = form.name.trim();
    const paths = form.paths.map((p) => p.trim()).filter(Boolean);
    if (!name || paths.length === 0) {
      toast('请填写媒体库名称并至少添加一个目录路径');
      return;
    }
    setSaving(true);
    try {
      const payload = { name, kind: form.kind, paths };
      if (form.id) {
        await endpoints.patchLibrary(form.id, payload);
        toast('媒体库已更新');
      } else {
        await endpoints.createLibrary(payload);
        toast('媒体库已创建');
      }
      setForm(null);
      await load();
    } catch (e) {
      handleAdminError(e, '保存媒体库失败');
    } finally {
      setSaving(false);
    }
  }

  async function scanAll() {
    setBusy(true);
    try {
      const res = await endpoints.triggerScan();
      toast('扫描完成，共 ' + (res.items || 0) + ' 个媒体条目');
      await load();
    } catch (e) {
      handleAdminError(e, '扫描媒体库失败');
    } finally {
      setBusy(false);
    }
  }

  async function scanOne(lib: LibraryDto) {
    setBusy(true);
    try {
      const res = await endpoints.scanLibrary(lib.id);
      toast('「' + lib.name + '」扫描完成，共 ' + (res.items || 0) + ' 个媒体条目');
      await load();
    } catch (e) {
      handleAdminError(e, '扫描媒体库失败');
    } finally {
      setBusy(false);
    }
  }

  async function remove(lib: LibraryDto) {
    if (!window.confirm('确定删除媒体库「' + lib.name + '」吗？此操作不会删除本地媒体文件。')) return;
    setBusy(true);
    try {
      await endpoints.deleteLibrary(lib.id);
      toast('已删除媒体库「' + lib.name + '」');
      await load();
    } catch (e) {
      handleAdminError(e, '删除媒体库失败');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div>
      <div className="bz-toolbar">
        <button className="btn btn-primary" type="button" disabled={!canAct} onClick={() => setForm({ ...EMPTY_FORM, paths: [''] })}>
          <IPlus width={16} height={16} />新增媒体库
        </button>
        <button className="btn btn-secondary" type="button" disabled={!canAct || busy} onClick={() => void scanAll()}>
          <IRefresh width={16} height={16} />扫描媒体库文件
        </button>
        <span className="bz-grow" />
        <span style={{ color: 'var(--text-dim)', fontSize: 'var(--text-xs)' }}>共 {libraries.length} 个媒体库</span>
      </div>

      {!canAct ? (
        <div className="notice" role="alert"><strong>权限不足</strong><span>仅管理员可管理媒体库。</span></div>
      ) : null}

      {loading ? (
        <div className="state-box"><p>正在加载媒体库…</p></div>
      ) : error ? (
        <div className="state-box" role="alert">
          <h3>无法获取媒体库</h3>
          <p>{error}</p>
          <div className="state-actions"><button className="btn btn-primary" type="button" onClick={() => void load()}>重新加载</button></div>
        </div>
      ) : libraries.length === 0 ? (
        <div className="state-box">
          <h3>还没有媒体库</h3>
          <p>添加本地目录并指定内容类型后，即可开始扫描并建立媒体索引。</p>
          <div className="state-actions">
            <button className="btn btn-primary" type="button" disabled={!canAct} onClick={() => setForm({ ...EMPTY_FORM, paths: [''] })}>新增媒体库</button>
            <button className="btn btn-secondary" type="button" onClick={() => navigate('/')}>返回首页</button>
          </div>
        </div>
      ) : (
        <div className="surface bz-table-wrap">
          <table className="bz-table">
            <thead>
              <tr><th>名称</th><th>内容类型</th><th>目录路径</th><th>条目数</th><th>操作</th></tr>
            </thead>
            <tbody>
              {libraries.map((lib) => {
                const allPaths = lib.paths && lib.paths.length > 0 ? lib.paths : (lib.path ? [lib.path] : []);
                return (
                  <tr key={lib.id}>
                    <td><strong>{lib.name}</strong></td>
                    <td><span className="bz-badge">{kindLabel(lib.kind)}</span></td>
                    <td title={allPaths.join('；')} style={{ maxWidth: 380, overflow: 'hidden', textOverflow: 'ellipsis' }}>{allPaths.join('；') || '—'}</td>
                    <td className="num">{lib.itemCount}</td>
                    <td>
                      <div className="bz-actions">
                        <button className="bz-mini-btn" type="button" disabled={!canAct} onClick={() => setForm({ id: lib.id, name: lib.name, kind: lib.kind || 'movie', paths: [...(allPaths.length ? allPaths : [''])] })}><IEdit width={14} height={14} />编辑</button>
                        <button className="bz-mini-btn" type="button" disabled={!canAct || busy} onClick={() => void scanOne(lib)}><IRefresh width={14} height={14} />扫描</button>
                        <button className="bz-mini-btn danger" type="button" disabled={!canAct || busy} onClick={() => void remove(lib)}><ITrash width={14} height={14} />删除</button>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {form ? (
        <div className="modal-backdrop" role="presentation" onClick={(e) => { if (e.target === e.currentTarget && !saving) setForm(null); }}>
          <div className="modal-card" role="dialog" aria-modal="true" aria-labelledby="lib-form-title">
            <h2 id="lib-form-title">{form.id ? '编辑媒体库' : '新增媒体库'}</h2>
            <div className="modal-form">
              <label>显示名称
                <input className="bz-input" type="text" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="例如：电影" />
              </label>
              <label>内容类型
                <select className="bz-select" value={form.kind} onChange={(e) => setForm({ ...form, kind: e.target.value })}>
                  {KINDS.map((k) => <option key={k.value} value={k.value}>{k.label}</option>)}
                </select>
              </label>
              <div>
                <span style={{ fontSize: 'var(--text-sm)', color: 'var(--text-secondary)' }}>本地目录（可添加多个根目录）</span>
                <div className="path-list" style={{ marginTop: 6 }}>
                  {form.paths.map((p, i) => (
                    <div className="path-row" key={i}>
                      <input className="bz-input" type="text" value={p} onChange={(e) => setForm({ ...form, paths: form.paths.map((v, idx) => idx === i ? e.target.value : v) })} placeholder="服务器上的绝对路径" />
                      <button className="btn btn-secondary" type="button" onClick={() => setPickerIndex(i)}>浏览…</button>
                      <button className="btn btn-ghost" type="button" title="移除该路径" disabled={form.paths.length <= 1} onClick={() => setForm({ ...form, paths: form.paths.filter((_, idx) => idx !== i) })}><ITrash width={16} height={16} /></button>
                    </div>
                  ))}
                </div>
                <button className="btn btn-ghost" type="button" style={{ marginTop: 'var(--space-2)' }} onClick={() => setForm({ ...form, paths: [...form.paths, ''] })}><IPlus width={16} height={16} />添加路径</button>
              </div>
            </div>
            <div className="modal-actions">
              <button className="btn btn-ghost" type="button" disabled={saving} onClick={() => setForm(null)}>取消</button>
              <button className="btn btn-primary" type="button" disabled={saving} onClick={() => void save()}>{saving ? '保存中…' : '保存'}</button>
            </div>
          </div>
        </div>
      ) : null}

      {form && pickerIndex !== null ? (
        <DirectoryPicker
          open={pickerIndex !== null}
          initialPath={form.paths[pickerIndex] || ''}
          onSelect={(p) => {
            setForm((prev) => prev ? { ...prev, paths: prev.paths.map((v, i) => i === pickerIndex ? p : v) } : prev);
            setPickerIndex(null);
          }}
          onClose={() => setPickerIndex(null)}
        />
      ) : null}
    </div>
  );
}
