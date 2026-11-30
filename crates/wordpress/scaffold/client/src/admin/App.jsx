import { useCallback, useEffect, useRef, useState } from 'react';
import { NavLink, Navigate, Route, Routes, useLocation } from 'react-router-dom';
import { api } from '../shared/api.js';
import { AdminContext, can } from './context.js';
import BuildWpLogo from './components/BuildWpLogo.jsx';
import Icon from './components/Icon.jsx';
import Comments from './pages/Comments.jsx';
import ContentEdit from './pages/ContentEdit.jsx';
import ContentList from './pages/ContentList.jsx';
import Dashboard from './pages/Dashboard.jsx';
import ImportData from './pages/Import.jsx';
import Login from './pages/Login.jsx';
import MediaLibrary from './pages/MediaLibrary.jsx';
import Settings from './pages/Settings.jsx';
import Setup from './pages/Setup.jsx';
import Submissions from './pages/Submissions.jsx';
import Terms from './pages/Terms.jsx';
import Users from './pages/Users.jsx';

export default function App() {
  const [state, setState] = useState({ loading: true });
  const [counts, setCounts] = useState({});
  const [open, setOpen] = useState(false);
  const [logoutError, setLogoutError] = useState('');
  const [signingOut, setSigningOut] = useState(false);
  const location = useLocation();
  const main = useRef(null);
  const menu = useRef(null);
  const refreshCounts = useCallback(() => {
    api('/api/admin/stats').then(setCounts).catch(() => setCounts({}));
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
    } catch (error) { setState({ loading: false, error: error.message }); }
  }, [refreshCounts]);
  useEffect(() => { load(); }, [load]);
  useEffect(() => { setOpen(false); main.current?.focus(); }, [location.pathname]);
  useEffect(() => {
    document.title = `Build WP · ${state.schema?.settings?.title || 'Admin workspace'}`;
  }, [state.schema?.settings?.title]);
  useEffect(() => {
    const expired = () => load();
    window.addEventListener('bwp:session-expired', expired);
    return () => window.removeEventListener('bwp:session-expired', expired);
  }, [load]);
  useEffect(() => {
    if (!open) return;
    const close = (e) => { if (e.key === 'Escape') { setOpen(false); menu.current?.focus(); } };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, [open]);

  if (state.loading || state.error) return <div className="adm-center"><div className="adm-card adm-state"><BuildWpLogo /><h1>{state.error ? 'Workspace unavailable' : 'Opening your workspace…'}</h1>{state.error ? <><p className="adm-error" role="alert">{state.error}</p><button type="button" onClick={load}>Try again</button></> : <p role="status">Connecting to your site.</p>}</div></div>;
  if (state.setup) return <Setup onDone={load} />;
  if (!state.user) return <Login onDone={load} member={state.member} />;
  const { user, schema } = state;
  const siteName = schema.settings?.title || 'Your website';
  const types = schema.types.filter((t) => can(user, 'editor') || t.slug !== 'page');
  const section = location.pathname.startsWith('/content/') ? schema.types.find((t) => t.slug === location.pathname.split('/')[2])?.label : location.pathname.startsWith('/terms/') ? 'Taxonomies' : ({ '/': 'Overview', '/media': 'Media library', '/comments': 'Comments', '/submissions': 'Form inbox', '/users': 'Users & access', '/settings': 'Site settings', '/import': 'Import WordPress data' }[location.pathname]);
  const link = (to, label, icon, count, end = false) => <NavLink key={to} to={to} end={end}><Icon name={icon} /><span>{label}</span>{count > 0 && <span className="adm-count">{count}</span>}</NavLink>;
  const guard = (role, children) => can(user, role) ? children : <Navigate to="/" replace />;
  const logout = async () => {
    setSigningOut(true); setLogoutError('');
    try { await api('/api/auth/logout', { method: 'POST' }); await load(); }
    catch (error) { setLogoutError(error.message); }
    finally { setSigningOut(false); }
  };
  return <AdminContext.Provider value={{ user, schema, reload: load, refreshCounts }}>
    <div className="adm">
      <a className="adm-skip" href="#workspace-main">Skip to content</a>
      <aside className={`adm-nav ${open ? 'is-open' : ''}`} id="workspace-navigation" aria-label="Workspace sidebar">
        <NavLink to="/" className="adm-brand-wrap" aria-label="Build WP dashboard"><BuildWpLogo /></NavLink>
        <div className="adm-site-label"><span className="adm-site-dot" /><span>{siteName}</span><small>WORKSPACE</small></div>
        <nav aria-label="Main navigation">
          <div className="adm-nav-label">Workspace</div>{link('/', 'Overview', 'dashboard', null, true)}
          <div className="adm-nav-label">Content</div>
          {types.map((type) => link(`/content/${type.slug}`, type.label, 'content'))}
          {can(user, 'editor') && schema.taxonomies.map((tax) => link(`/terms/${tax.slug}`, tax.label, 'terms'))}
          {link('/media', 'Media library', 'media')}
          {can(user, 'editor') && <><div className="adm-nav-label">Community</div>{link('/comments', 'Comments', 'comments', counts.pendingComments)}{link('/submissions', 'Form inbox', 'inbox', counts.unreadSubmissions)}</>}
          {can(user, 'admin') && <><div className="adm-nav-label">Manage</div>{link('/users', 'Users & access', 'users')}{link('/settings', 'Site settings', 'settings')}{link('/import', 'Import WordPress data', 'plus')}</>}
        </nav>
        <div className="adm-me"><div className="adm-row"><span className="adm-avatar">{user.name.slice(0, 1).toUpperCase()}</span><div><strong>{user.name}</strong><small>{user.role}</small></div></div><button type="button" disabled={signingOut} onClick={logout}>{signingOut ? 'Signing out…' : 'Sign out'}</button>{logoutError && <p role="alert">{logoutError}</p>}</div>
      </aside>
      {open && <button className="adm-nav-scrim" type="button" aria-label="Close navigation" onClick={() => setOpen(false)} />}
      <div className="adm-workspace">
        <header className="adm-topbar"><button ref={menu} className="adm-menu-button" type="button" aria-controls="workspace-navigation" aria-expanded={open} aria-label="Toggle navigation" onClick={() => setOpen(!open)}><Icon name={open ? 'close' : 'menu'} /></button><BuildWpLogo compact /><div className="adm-breadcrumb"><span>{siteName}</span><span aria-hidden="true">/</span><strong>{section || 'Content editor'}</strong></div><a className="adm-visit" href="/" target="_blank" rel="noreferrer">View website <Icon name="external" /></a></header>
        <main className="adm-main" id="workspace-main" ref={main} tabIndex={-1}>
          <Routes>
            <Route path="/" element={<Dashboard />} />
            <Route path="/content/:type" element={<ContentList key={location.pathname} />} />
            <Route path="/content/:type/new" element={<ContentEdit key={location.pathname} />} />
            <Route path="/content/:type/:id" element={<ContentEdit key={location.pathname} />} />
            <Route path="/terms/:taxonomy" element={guard('editor', <Terms key={location.pathname} />)} />
            <Route path="/media" element={<MediaLibrary />} />
            <Route path="/comments" element={guard('editor', <Comments />)} />
            <Route path="/submissions" element={guard('editor', <Submissions />)} />
            <Route path="/users" element={guard('admin', <Users />)} />
            <Route path="/settings" element={guard('admin', <Settings />)} />
            <Route path="/import" element={guard('admin', <ImportData />)} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </main>
        <footer className="adm-footer"><BuildWpLogo compact /><span>Built with Build WP</span><span className="adm-footer-note">Your content, in your control.</span></footer>
      </div>
    </div>
  </AdminContext.Provider>;
}
