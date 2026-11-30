import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';
import MediaPicker from '../components/MediaPicker.jsx';

export default function Settings() {
  const { reload } = useAdmin();
  const [s, setS] = useState(null);
  const [pages, setPages] = useState([]);
  const [message, setMessage] = useState('');
  const [saving, setSaving] = useState(false);
  const [pagesError, setPagesError] = useState('');
  useEffect(() => {
    api('/api/admin/settings').then(setS).catch((e) => setMessage(e.message));
    api('/api/admin/content?type=page&status=publish&perPage=200').then((r) => setPages(r.items)).catch((e) => setPagesError(e.message));
  }, []);
  if (!s) return <p role={message ? 'alert' : 'status'} className={message ? 'adm-error' : ''}>{message || 'Loading settings…'}</p>;
  const set = (patch) => setS((x) => ({ ...x, ...patch }));
  // Pages imported from WordPress are referred to by their WordPress id; new ones by their own.
  const pageValue = (p) => String(p.wpId ?? p._id);

  const save = async (e) => {
    e.preventDefault();
    setSaving(true);
    setMessage('');
    try {
      const body = { title: s.title, tagline: s.tagline, logo: s.logo || null, icon: s.icon || null, postsPerPage: Number(s.postsPerPage), showOnFront: s.showOnFront, pageOnFront: s.pageOnFront || null, pageForPosts: s.pageForPosts || null, usersCanRegister: Boolean(s.usersCanRegister), commentModeration: Boolean(s.commentModeration) };
      setS(await api('/api/admin/settings', { method: 'PUT', body }));
      setMessage('Saved.');
      await reload();
    } catch (err) {
      setMessage(err.message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <form className="adm-form adm-settings" onSubmit={save}>
      <div><span className="adm-eyebrow">MAKE IT YOURS</span><h1>Site settings</h1><p className="adm-muted">Identity, reading preferences, and the details that make this site yours.</p></div>
      <div className="adm-card">
        <h2>Site</h2>
        <label>
          Site title <input value={s.title ?? ''} onChange={(e) => set({ title: e.target.value })} />
        </label>
        <label>
          Tagline <input value={s.tagline ?? ''} onChange={(e) => set({ tagline: e.target.value })} />
        </label>
        <div className="adm-field">
          <span>Logo</span>
          <MediaPicker value={s.logo ? { url: s.logo } : null} onChange={(m) => set({ logo: m?.url ?? null })} />
        </div>
        <div className="adm-field">
          <span>Site icon</span>
          <MediaPicker value={s.icon ? { url: s.icon } : null} onChange={(m) => set({ icon: m?.url ?? null })} />
        </div>
      </div>
      <div className="adm-card">
        <h2>Content import & team access</h2>
        <p className="adm-muted">Upload the JSON file the Build WP Site Exporter plugin downloads to load your WordPress pages, posts, terms, media and menus into this site.</p>
        <p className="adm-inline">Re-importing keeps your edits unless you choose to overwrite them. Login accounts are never imported or wiped.</p>
        <Link to="/import">Import WordPress data →</Link>{' '}
        <Link to="/users">Manage real users, roles, and passwords →</Link>
      </div>
      <div className="adm-card">
        <h2>Reading</h2>
        {pagesError && <p className="adm-error" role="alert">Page choices could not load: {pagesError}. Reload before changing front-page settings.</p>}
        <label className="adm-check">
          <input type="radio" checked={s.showOnFront === 'posts'} onChange={() => set({ showOnFront: 'posts' })} /> The front page shows the latest posts
        </label>
        <label className="adm-check">
          <input type="radio" checked={s.showOnFront === 'page'} onChange={() => set({ showOnFront: 'page' })} /> The front page shows a page
        </label>
        {s.showOnFront === 'page' && (
          <>
            <label>
              Front page
              <select value={String(s.pageOnFront ?? '')} onChange={(e) => set({ pageOnFront: e.target.value })}>
                <option value="">—</option>
                {pages.map((p) => (
                  <option key={p._id} value={pageValue(p)}>
                    {p.title}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Posts page
              <select value={String(s.pageForPosts ?? '')} onChange={(e) => set({ pageForPosts: e.target.value })}>
                <option value="">—</option>
                {pages.map((p) => (
                  <option key={p._id} value={pageValue(p)}>
                    {p.title}
                  </option>
                ))}
              </select>
            </label>
          </>
        )}
        <label>
          Posts per page <input type="number" min={1} max={100} value={s.postsPerPage} onChange={(e) => set({ postsPerPage: e.target.value })} />
        </label>
      </div>
      <div className="adm-card">
        <h2>Members and comments</h2>
        <label className="adm-check">
          <input type="checkbox" checked={Boolean(s.usersCanRegister)} onChange={(e) => set({ usersCanRegister: e.target.checked })} /> Anyone can sign up as a member
        </label>
        <label className="adm-check">
          <input type="checkbox" checked={Boolean(s.commentModeration)} onChange={(e) => set({ commentModeration: e.target.checked })} /> Comments wait for approval
        </label>
      </div>
      {message && <p role={message === 'Saved.' ? 'status' : 'alert'} className={message === 'Saved.' ? 'adm-ok' : 'adm-error'}>{message}</p>}
      <button className="adm-primary" type="submit" disabled={saving}>
        {saving ? 'Saving…' : 'Save settings'}
      </button>
    </form>
  );
}
