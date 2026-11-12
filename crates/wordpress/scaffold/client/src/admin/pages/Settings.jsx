import { useEffect, useState } from 'react';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';
import MediaPicker from '../components/MediaPicker.jsx';

export default function Settings() {
  const { reload } = useAdmin();
  const [s, setS] = useState(null);
  const [pages, setPages] = useState([]);
  const [message, setMessage] = useState('');
  useEffect(() => {
    api('/api/admin/settings').then(setS).catch((e) => setMessage(e.message));
    api('/api/admin/content?type=page&status=publish&perPage=200').then((r) => setPages(r.items)).catch(() => {});
  }, []);
  if (!s) return <p>{message || 'Loading…'}</p>;
  const set = (patch) => setS((x) => ({ ...x, ...patch }));
  // Pages imported from WordPress are referred to by their WordPress id; new ones by their own.
  const pageValue = (p) => String(p.wpId ?? p._id);

  const save = async (e) => {
    e.preventDefault();
    try {
      const body = { title: s.title, tagline: s.tagline, logo: s.logo || null, icon: s.icon || null, postsPerPage: Number(s.postsPerPage), showOnFront: s.showOnFront, pageOnFront: s.pageOnFront || null, pageForPosts: s.pageForPosts || null, usersCanRegister: Boolean(s.usersCanRegister), commentModeration: Boolean(s.commentModeration) };
      setS(await api('/api/admin/settings', { method: 'PUT', body }));
      setMessage('Saved.');
      reload();
    } catch (err) {
      setMessage(err.message);
    }
  };

  return (
    <form className="adm-form adm-settings" onSubmit={save}>
      <h1>Settings</h1>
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
        <h2>Reading</h2>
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
      {message && <p className={message === 'Saved.' ? 'adm-ok' : 'adm-error'}>{message}</p>}
      <button className="adm-primary" type="submit">
        Save settings
      </button>
    </form>
  );
}
