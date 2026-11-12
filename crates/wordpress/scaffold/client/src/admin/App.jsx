import { useCallback, useEffect, useState } from 'react';
import { NavLink, Navigate, Route, Routes } from 'react-router-dom';
import { api } from '../shared/api.js';
import { AdminContext, can } from './context.js';
import Comments from './pages/Comments.jsx';
import ContentEdit from './pages/ContentEdit.jsx';
import ContentList from './pages/ContentList.jsx';
import Dashboard from './pages/Dashboard.jsx';
import Login from './pages/Login.jsx';
import MediaLibrary from './pages/MediaLibrary.jsx';
import Settings from './pages/Settings.jsx';
import Setup from './pages/Setup.jsx';
import Submissions from './pages/Submissions.jsx';
import Terms from './pages/Terms.jsx';
import Users from './pages/Users.jsx';

// The admin portal: first-run setup, sign-in, then the dashboard, every content type, taxonomies,
// media, comments, form submissions, users and settings, as the site's schema describes them.
export default function App() {
  const [state, setState] = useState({ loading: true });
  const [counts, setCounts] = useState({ comments: 0, submissions: 0 });

  const refreshCounts = useCallback(() => {
    api('/api/admin/stats')
      .then((s) => setCounts({ comments: s.pendingComments ?? 0, submissions: s.unreadSubmissions ?? 0 }))
      .catch(() => {});
  }, []);

  const load = useCallback(async () => {
    try {
      const setup = await api('/api/admin/setup');
      if (setup.needed) return setState({ loading: false, setup: true });
      const me = await api('/api/auth/me');
      if (!me.user || !can(me.user, 'author')) return setState({ loading: false, user: null, member: Boolean(me.user) });
      const schema = await api('/api/admin/schema');
      setState({ loading: false, user: me.user, schema });
      refreshCounts();
    } catch (e) {
      setState({ loading: false, error: e.message });
    }
  }, [refreshCounts]);

  useEffect(() => {
    load();
  }, [load]);

  if (state.loading) return <div className="adm-center">Loading…</div>;
  if (state.error) return <div className="adm-center adm-error">{state.error}</div>;
  if (state.setup) return <Setup onDone={load} />;
  if (!state.user) return <Login onDone={load} member={state.member} />;

  const { user, schema } = state;
  const logout = async () => {
    await api('/api/auth/logout', { method: 'POST' }).catch(() => {});
    load();
  };

  return (
    <AdminContext.Provider value={{ user, schema, reload: load, refreshCounts }}>
      <div className="adm">
        <aside className="adm-nav">
          <a className="adm-brand" href="/">
            {schema.settings?.title || 'Site'}
          </a>
          <NavLink to="/" end>
            Dashboard
          </NavLink>
          {schema.types
            .filter((t) => can(user, 'editor') || t.slug !== 'page')
            .map((t) => (
              <NavLink key={t.slug} to={`/content/${t.slug}`}>
                {t.label}
              </NavLink>
            ))}
          {can(user, 'editor') &&
            schema.taxonomies.map((t) => (
              <NavLink key={t.slug} to={`/terms/${t.slug}`} className="adm-sub">
                {t.label}
              </NavLink>
            ))}
          <NavLink to="/media">Media</NavLink>
          {can(user, 'editor') && (
            <NavLink to="/comments">
              Comments {counts.comments > 0 && <span className="adm-count">{counts.comments}</span>}
            </NavLink>
          )}
          {can(user, 'editor') && (
            <NavLink to="/submissions">
              Form submissions {counts.submissions > 0 && <span className="adm-count">{counts.submissions}</span>}
            </NavLink>
          )}
          {can(user, 'admin') && <NavLink to="/users">Users</NavLink>}
          {can(user, 'admin') && <NavLink to="/settings">Settings</NavLink>}
          <div className="adm-me">
            <span>
              {user.name} <small>({user.role})</small>
            </span>
            <button type="button" onClick={logout}>
              Sign out
            </button>
          </div>
        </aside>
        <main className="adm-main">
          <Routes>
            <Route path="/" element={<Dashboard />} />
            <Route path="/content/:type" element={<ContentList />} />
            <Route path="/content/:type/new" element={<ContentEdit />} />
            <Route path="/content/:type/:id" element={<ContentEdit />} />
            <Route path="/terms/:taxonomy" element={<Terms />} />
            <Route path="/media" element={<MediaLibrary />} />
            <Route path="/comments" element={<Comments />} />
            <Route path="/submissions" element={<Submissions />} />
            <Route path="/users" element={<Users />} />
            <Route path="/settings" element={<Settings />} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </main>
      </div>
    </AdminContext.Provider>
  );
}
