import { useCallback, useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../../shared/api.js';
import { can, useAdmin } from '../context.js';
import Icon from '../components/Icon.jsx';

export default function Dashboard() {
  const { schema, user } = useAdmin();
  const [stats, setStats] = useState(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError(''); setStats(null);
    api('/api/admin/stats').then(setStats).catch((e) => setError(e.message));
  }, []);
  useEffect(load, [load]);
  const types = schema.types.filter((type) => can(user, 'editor') || type.slug !== 'page');
  const total = Object.values(stats?.content ?? {}).reduce((sum, counts) => sum + (counts.publish ?? 0), 0);
  return <>
    <div className="adm-head"><div><span className="adm-eyebrow">WORKSPACE OVERVIEW</span><h1>Welcome back, {user.name}.</h1><p className="adm-muted">A little overview. A lot of possibilities.</p></div><span className="adm-badge">{user.role}</span></div>
    <section className="adm-welcome"><div><span className="adm-eyebrow">{schema.settings?.title || 'YOUR WEBSITE'}</span><h2>Your next great update<br />starts here.</h2><p>Create something new, refine a page, or give your content a little attention.</p><div className="adm-row">{types[0] && <Link className="adm-primary" to={`/content/${types[0].slug}/new`}><Icon name="plus" /> Create {types[0].singular || 'content'}</Link>}<a href="/" target="_blank" rel="noreferrer">View your site <Icon name="external" /></a></div></div><div className="adm-welcome-art" aria-hidden="true"><span /><span /><span /><Icon name="content" width="64" height="64" /></div></section>
    {error && <div className="adm-card" role="alert"><h2>Could not load the overview</h2><p className="adm-error">{error}</p><button type="button" onClick={load}>Try again</button></div>}
    {!stats && !error && <div className="adm-grid" role="status" aria-label="Loading site statistics">{[1, 2, 3].map((n) => <div key={n} className="adm-card adm-skeleton">Loading…</div>)}</div>}
    {stats && <>
      <div className="adm-section-head"><h2>At a glance</h2><span className="adm-inline">Live counts from your site{!can(user, 'editor') && ' · your content only'}</span></div>
      <div className="adm-grid adm-stats">
        {types.map((type) => { const counts = stats.content?.[type.slug] ?? {}; return <Link key={type.slug} to={`/content/${type.slug}`} className="adm-card adm-stat"><div className="adm-stat-label"><Icon name="content" />{type.label}<Icon name="arrow" /></div><strong>{counts.publish ?? 0}</strong><span>Published <small>{counts.draft ?? 0} drafts</small></span></Link>; })}
        <Link to="/media" className="adm-card adm-stat"><div className="adm-stat-label"><Icon name="media" />Media library<Icon name="arrow" /></div><strong>{stats.media ?? 0}</strong><span>Files in your library</span></Link>
      </div>
      <div className="adm-dashboard-columns"><section className="adm-card"><div className="adm-section-head"><h2>Keep things moving</h2><Icon name="dashboard" /></div>{can(user, 'editor') ? <><Link className="adm-action-row" to="/comments"><span className="adm-action-icon"><Icon name="comments" /></span><span><strong>Comments to review</strong><small>{stats.pendingComments ? 'Your readers have something to say.' : 'You’re all caught up.'}</small></span><b>{stats.pendingComments ?? 0}</b><Icon name="arrow" /></Link><Link className="adm-action-row" to="/submissions"><span className="adm-action-icon"><Icon name="inbox" /></span><span><strong>Unread form submissions</strong><small>Keep the conversation going.</small></span><b>{stats.unreadSubmissions ?? 0}</b><Icon name="arrow" /></Link></> : <p className="adm-muted">Your published work and drafts are above. Choose a content type to continue editing.</p>}{total === 0 && <p className="adm-note">No published content yet. Start with a draft, or use Build WP desktop to import your WordPress export.</p>}</section>
        <section className="adm-card adm-workspace-note"><span className="adm-eyebrow">MADE FOR YOUR CONTENT</span><h2>Everything in its place.</h2><p className="adm-muted">Your content types, taxonomies, and custom fields follow the imported site schema. Your public website keeps its own design.</p>{can(user, 'admin') ? <Link to="/settings">Manage site settings <Icon name="arrow" /></Link> : <Link to="/media">Explore the media library <Icon name="arrow" /></Link>}</section></div>
    </>}
  </>;
}
