import { useEffect, useState } from 'react';
import { formatDate } from '../../api';
import { endpoints } from '../../endpoints';
import { IEdit, IPlus, ITrash } from '../../icons';
import type { LibraryDto, UserDto } from '../../types';
import { currentAdmin, handleAdminError, toast } from './AdminLayout';

interface UserForm {
  id: string | null;
  name: string;
  password: string;
  isAdministrator: boolean;
  isDisabled: boolean;
  libraryIds: string[];
}

interface LibraryAssignForm {
  id: string;
  name: string;
  libraryIds: string[];
}

export default function UsersView() {
  const [users, setUsers] = useState<UserDto[]>([]);
  const [libraries, setLibraries] = useState<LibraryDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [form, setForm] = useState<UserForm | null>(null);
  const [libForm, setLibForm] = useState<LibraryAssignForm | null>(null);
  const [saving, setSaving] = useState(false);
  const [busy, setBusy] = useState(false);
  const me = currentAdmin();
  const canAct = me?.isAdministrator === true;

  async function load() {
    setLoading(true);
    setError('');
    try {
      const [u, l] = await Promise.all([endpoints.users({ pageSize: 500 }), endpoints.adminLibraries({ pageSize: 500 })]);
      setUsers(u.items || []);
      setLibraries(l.items || []);
    } catch (e) {
      handleAdminError(e, '无法获取用户列表');
      setError(e instanceof Error ? e.message : '无法获取用户列表');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => { void load(); }, []);

  function toggleId(list: string[], id: string): string[] {
    return list.includes(id) ? list.filter((x) => x !== id) : [...list, id];
  }

  async function saveUser() {
    if (!form) return;
    const name = form.name.trim();
    if (!name) { toast('请填写用户名'); return; }
    setSaving(true);
    try {
      const body = {
        name,
        password: form.password || undefined,
        isAdministrator: form.isAdministrator,
        isDisabled: form.isDisabled,
        libraryIds: form.libraryIds,
      };
      if (form.id) {
        await endpoints.patchUser(form.id, body);
        toast('账号已更新');
      } else {
        await endpoints.createUser(body);
        toast('账号已创建');
      }
      setForm(null);
      await load();
    } catch (e) {
      handleAdminError(e, '保存账号失败');
    } finally {
      setSaving(false);
    }
  }

  async function saveUserLibraries() {
    if (!libForm) return;
    setSaving(true);
    try {
      await endpoints.setUserLibraries(libForm.id, libForm.libraryIds);
      toast('已更新账号可见媒体库');
      setLibForm(null);
      await load();
    } catch (e) {
      handleAdminError(e, '设置媒体库失败');
    } finally {
      setSaving(false);
    }
  }

  async function remove(u: UserDto) {
    if (!window.confirm('确定删除账号「' + u.name + '」吗？')) return;
    setBusy(true);
    try {
      await endpoints.deleteUser(u.id);
      toast('已删除账号「' + u.name + '」');
      await load();
    } catch (e) {
      handleAdminError(e, '删除账号失败');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div>
      <div className="bz-toolbar">
        <button className="btn btn-primary" type="button" disabled={!canAct} onClick={() => setForm({ id: null, name: '', password: '', isAdministrator: false, isDisabled: false, libraryIds: [] })}>
          <IPlus width={16} height={16} />新增账号
        </button>
        <span className="bz-grow" />
        <span style={{ color: 'var(--text-dim)', fontSize: 'var(--text-xs)' }}>共 {users.length} 个本地账号 · {libraries.length} 个媒体库</span>
      </div>

      {!canAct ? <div className="notice" role="alert"><strong>权限不足</strong><span>仅管理员可管理账号与权限。</span></div> : null}

      {loading ? (
        <div className="state-box"><p>正在加载账号列表…</p></div>
      ) : error ? (
        <div className="state-box" role="alert">
          <h3>无法获取用户列表</h3>
          <p>{error}</p>
          <div className="state-actions"><button className="btn btn-primary" type="button" onClick={() => void load()}>重新加载</button></div>
        </div>
      ) : users.length === 0 ? (
        <div className="state-box">
          <h3>还没有本地账号</h3>
          <p>创建账号并分配可见媒体库后，用户即可登录访问。</p>
          <div className="state-actions"><button className="btn btn-primary" type="button" disabled={!canAct} onClick={() => setForm({ id: null, name: '', password: '', isAdministrator: false, isDisabled: false, libraryIds: [] })}>新增账号</button></div>
        </div>
      ) : (
        <div className="surface bz-table-wrap">
          <table className="bz-table">
            <thead>
              <tr><th>账号</th><th>管理员</th><th>禁用</th><th>可见库数</th><th>创建时间</th><th>操作</th></tr>
            </thead>
            <tbody>
              {users.map((u) => (
                <tr key={u.id}>
                  <td><strong>{u.name}</strong>{me?.id === u.id ? <span className="bz-badge" style={{ marginLeft: 8 }}>当前账号</span> : null}</td>
                  <td><span className={'bz-badge' + (u.isAdministrator ? '' : ' muted')}>{u.isAdministrator ? '是' : '否'}</span></td>
                  <td><span className={'bz-badge' + (u.isDisabled ? ' danger' : ' muted')}>{u.isDisabled ? '是' : '否'}</span></td>
                  <td className="num">{u.libraryIds.length}</td>
                  <td>{formatDate(u.createdAt)}</td>
                  <td>
                    <div className="bz-actions">
                      <button className="bz-mini-btn" type="button" disabled={!canAct} onClick={() => setForm({ id: u.id, name: u.name, password: '', isAdministrator: u.isAdministrator, isDisabled: u.isDisabled, libraryIds: [...u.libraryIds] })}><IEdit width={14} height={14} />编辑</button>
                      <button className="bz-mini-btn" type="button" disabled={!canAct} onClick={() => setLibForm({ id: u.id, name: u.name, libraryIds: [...u.libraryIds] })}>设置媒体库</button>
                      <button className="bz-mini-btn danger" type="button" disabled={!canAct || busy || me?.id === u.id} title={me?.id === u.id ? '不能删除当前登录账号' : '删除账号'} onClick={() => void remove(u)}><ITrash width={14} height={14} />删除</button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {form ? (
        <div className="modal-backdrop" role="presentation" onClick={(e) => { if (e.target === e.currentTarget && !saving) setForm(null); }}>
          <div className="modal-card" role="dialog" aria-modal="true" aria-labelledby="user-form-title">
            <h2 id="user-form-title">{form.id ? '编辑账号' : '新增账号'}</h2>
            <div className="modal-form">
              <label>用户名
                <input className="bz-input" type="text" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="登录用户名" />
              </label>
              <label>密码
                <input className="bz-input" type="password" value={form.password} onChange={(e) => setForm({ ...form, password: e.target.value })} placeholder={form.id ? '留空表示不修改密码' : '可留空，留空则不设密码'} autoComplete="new-password" />
              </label>
              <div className="check-grid">
                <label className="check-item"><input type="checkbox" checked={form.isAdministrator} onChange={(e) => setForm({ ...form, isAdministrator: e.target.checked })} />管理员</label>
                {form.id ? (
                  <label className="check-item"><input type="checkbox" checked={form.isDisabled} onChange={(e) => setForm({ ...form, isDisabled: e.target.checked })} />禁用账号</label>
                ) : null}
              </div>
              <div>
                <span style={{ display: 'block', fontSize: 'var(--text-sm)', color: 'var(--text-secondary)', marginBottom: 6 }}>可见媒体库（不勾选则不分配任何媒体库）</span>
                <div className="check-grid">
                  {libraries.length > 0 ? libraries.map((lib) => (
                    <label className="check-item" key={lib.id}>
                      <input type="checkbox" checked={form.libraryIds.includes(lib.id)} onChange={() => setForm({ ...form, libraryIds: toggleId(form.libraryIds, lib.id) })} />
                      {lib.name}
                    </label>
                  )) : <span style={{ color: 'var(--text-dim)', fontSize: 'var(--text-xs)' }}>暂无媒体库，请先在「媒体库」中添加本地目录。</span>}
                </div>
              </div>
            </div>
            <div className="modal-actions">
              <button className="btn btn-ghost" type="button" disabled={saving} onClick={() => setForm(null)}>取消</button>
              <button className="btn btn-primary" type="button" disabled={saving} onClick={() => void saveUser()}>{saving ? '保存中…' : '保存'}</button>
            </div>
          </div>
        </div>
      ) : null}

      {libForm ? (
        <div className="modal-backdrop" role="presentation" onClick={(e) => { if (e.target === e.currentTarget && !saving) setLibForm(null); }}>
          <div className="modal-card" role="dialog" aria-modal="true" aria-labelledby="assign-title">
            <h2 id="assign-title">设置「{libForm.name}」的可见媒体库</h2>
            <div className="check-grid">
              {libraries.length > 0 ? libraries.map((lib) => (
                <label className="check-item" key={lib.id}>
                  <input type="checkbox" checked={libForm.libraryIds.includes(lib.id)} onChange={() => setLibForm({ ...libForm, libraryIds: toggleId(libForm.libraryIds, lib.id) })} />
                  {lib.name}
                </label>
              )) : <span style={{ color: 'var(--text-dim)', fontSize: 'var(--text-xs)' }}>暂无媒体库</span>}
            </div>
            <div className="modal-actions">
              <button className="btn btn-ghost" type="button" disabled={saving} onClick={() => setLibForm(null)}>取消</button>
              <button className="btn btn-primary" type="button" disabled={saving} onClick={() => void saveUserLibraries()}>{saving ? '保存中…' : '保存'}</button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
