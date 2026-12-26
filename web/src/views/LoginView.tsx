import { useState, type FormEvent } from 'react';
import { ApiError } from '../api';
import { MarkIcon } from '../icons';
import { ThemeSwitcher } from '../theme';

export default function LoginView({ onLogin }: { onLogin: (username: string, password: string) => Promise<void> }) {
  const [username, setUsername] = useState('admin');
  const [password, setPassword] = useState('');
  const [error, setError] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setError('');
    setSubmitting(true);
    try {
      await onLogin(username.trim(), password);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : '登录失败，请检查服务状态或账号密码');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <main className='login-stage'>
      <ThemeSwitcher />
      <div className='login-card surface'>
        <div className='login-brand'>
          <span className='brand-mark' aria-hidden='true'><MarkIcon size={52} /></span>
          <span><strong>BZMedia</strong><small>个人媒体中心</small></span>
        </div>
        <h1>登录媒体服务</h1>
        <p>使用本地账号登录，可见媒体库由管理员分配；扫描历史与播放记录按账号隔离，凭据仅用于调用本地 BZMedia API。</p>
        {error && <div className='notice notice-error' role='alert' style={{ marginBottom: 'var(--space-4)' }}><div><strong>登录失败：</strong>{error}</div></div>}
        <form className='login-form' onSubmit={submit}>
          <label htmlFor='user'>用户名</label>
          <input id='user' name='user' value={username} onChange={(e) => setUsername(e.target.value)} autoComplete='username' />
          <label htmlFor='pass'>密码</label>
          <input id='pass' name='pass' type='password' value={password} onChange={(e) => setPassword(e.target.value)} placeholder='如未设置密码可留空' autoComplete='current-password' />
          <button className='btn btn-primary' type='submit' disabled={submitting}>{submitting ? '登录中…' : '登录'}</button>
        </form>
        <div className='login-foot'>401 会话失效后在此重新登录</div>
      </div>
    </main>
  );
}
