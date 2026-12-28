import { useEffect, useState, type ReactNode } from 'react';
import { clearSession, getToken, setSession, ApiError } from './api';
import AppShell from './components/AppShell';
import { EmptyState } from './components/StateBox';
import { endpoints } from './endpoints';
import { navigate, parseRoute, useRoute } from './router';
import type { UserDto } from './types';
import LoginView from './views/LoginView';
import HomeView from './views/HomeView';
import LibraryView from './views/LibraryView';
import FavoritesView from './views/FavoritesView';
import HistoryView from './views/HistoryView';
import SearchView from './views/SearchView';
import DetailView from './views/DetailView';
import PlayerView from './views/PlayerView';
import AdminLayout from './views/admin/AdminLayout';
import DashboardView from './views/admin/DashboardView';
import LibrariesView from './views/admin/LibrariesView';
import UsersView from './views/admin/UsersView';
import JobsView from './views/admin/JobsView';
import SettingsView from './views/admin/SettingsView';
import ActivityView from './views/admin/ActivityView';
import PluginsView from './views/admin/PluginsView';
import NotificationsView from './views/admin/NotificationsView';

const ADMIN_SECTIONS: Record<string, () => ReactNode> = {
  '': DashboardView,
  dashboard: DashboardView,
  libraries: LibrariesView,
  plugins: PluginsView,
  notifications: NotificationsView,
  users: UsersView,
  jobs: JobsView,
  settings: SettingsView,
  activity: ActivityView,
};

export default function App() {
  const [user, setUser] = useState<UserDto | null>(null);
  const [ready, setReady] = useState(false);
  const route = useRoute();
  const { path, params } = parseRoute(route);

  useEffect(() => {
    if (!getToken()) { setReady(true); return; }
    endpoints.me().then((u) => setUser(u)).catch((e) => {
      if (e instanceof ApiError && e.status === 401) clearSession();
      setUser(null);
    }).finally(() => setReady(true));
  }, []);

  const login = async (username: string, password: string) => {
    const res = await endpoints.login(username, password);
    setSession(res.accessToken, res.user);
    setUser(res.user);
    navigate('/');
  };

  if (!ready) return null;
  if (!user || path === '/login') return <LoginView onLogin={login} />;

  let page: ReactNode;
  if (path === '/') page = <HomeView />;
  else if (path === '/library' || path === '/library/:id') page = <LibraryView key={params.libraryId || 'all'} />;
  else if (path === '/favorites') page = <FavoritesView />;
  else if (path === '/history') page = <HistoryView />;
  else if (path === '/search') page = <SearchView />;
  else if (path === '/item/:id') page = <DetailView key={params.itemId} />;
  else if (path === '/watch/:id') page = <PlayerView key={params.itemId} />;
  else if (path === '/admin' || path === '/admin/:section') {
    if (!user.isAdministrator) {
      page = <EmptyState title="需要管理员权限" desc="当前账号不是管理员，无法访问 BZMedia 控制台。" />;
    } else {
      const section = params.section || '';
      const View = ADMIN_SECTIONS[section] || DashboardView;
      page = <AdminLayout section={section}><View /></AdminLayout>;
    }
  } else page = <HomeView />;

  return <AppShell>{page}</AppShell>;
}
