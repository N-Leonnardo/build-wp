import { useEffect, useState } from 'react';
import { api } from '../../shared/api.js';
import { can, useAdmin } from '../context.js';
import Pager from '../components/Pager.jsx';

export default function MediaLibrary() {
  const { user } = useAdmin();
  const [page, setPage] = useState(1);
  const [result, setResult] = useState(null);
  const [selected, setSelected] = useState(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);

  const load = () => api(`/api/admin/media?page=${page}`).then(setResult).catch((e) => setMessage(e.message));
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page]);

  const upload = async (files) => {
    setBusy(true);
    setMessage('');
    for (const file of files) {
      const form = new FormData();
      form.append('file', file);
      await api('/api/admin/media', { method: 'POST', form }).catch((e) => setMessage(`${file.name}: ${e.message}`));
    }
    load();
    setBusy(false);
  };

  const save = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    const m = await api(`/api/admin/media/${selected._id}`, { method: 'PUT', body: { alt: f.get('alt'), title: f.get('title'), caption: f.get('caption') } }).catch((err) => setMessage(err.message));
    if (m) {
      setSelected(m);
      setMessage('Saved.');
      load();
    }
  };

  const remove = async () => {
    if (!window.confirm('Delete this file for good? Pages using it will show nothing in its place.')) return;
    try {
      await api(`/api/admin/media/${selected._id}`, { method: 'DELETE' });
      setSelected(null);
      load();
    } catch (e) { setMessage(e.message); }
  };

  return (
    <>
      <div className="adm-head">
        <h1>Media</h1>
        <label className="adm-field">
          {busy ? 'Uploading files…' : 'Upload files'} <input type="file" disabled={busy} multiple accept="image/*,application/pdf,video/mp4,video/webm,audio/*" onChange={(e) => upload([...(e.target.files ?? [])])} />
        </label>
      </div>
      {message && <p role={message === 'Saved.' ? 'status' : 'alert'} className={message === 'Saved.' ? 'adm-ok' : 'adm-error'}>{message}</p>}
      {!result && !message && <p role="status">Loading media library…</p>}
      {result?.items.length === 0 && <div className="adm-card adm-empty"><h2>A home for your media</h2><p>No files yet. Upload images, documents, audio, or video to begin.</p></div>}
      <div className="adm-split adm-split-right">
        <div className="adm-media-grid">
          {result?.items.map((m) => (
            <button type="button" key={m._id} aria-label={`Edit ${m.title || m.filename || 'media file'}`} aria-pressed={selected?._id === m._id} className={`adm-media-item ${selected?._id === m._id ? 'is-active' : ''}`} onClick={() => (setSelected(m), setMessage(''))}>
              {m.mimeType?.startsWith('image/') ? <img src={m.sizes?.thumbnail?.url ?? m.url} alt={m.alt ?? ''} loading="lazy" /> : <span>{m.filename}</span>}
            </button>
          ))}
        </div>
        {selected && (
          <form key={selected._id} className="adm-card adm-form" onSubmit={save}>
            {selected.mimeType?.startsWith('image/') && <img className="adm-preview" src={selected.url} alt="" />}
            <a href={selected.url} target="_blank" rel="noreferrer">
              {selected.url}
            </a>
            <label>
              Alternative text <input name="alt" defaultValue={selected.alt} />
            </label>
            <label>
              Title <input name="title" defaultValue={selected.title} />
            </label>
            <label>
              Caption <textarea name="caption" rows={2} defaultValue={selected.caption} />
            </label>
            <div className="adm-row">
              <button className="adm-primary" type="submit">
                Save
              </button>
              {can(user, 'editor') && (
                <button type="button" className="adm-link adm-danger" onClick={remove}>
                  Delete
                </button>
              )}
            </div>
          </form>
        )}
      </div>
      <Pager pagination={result?.pagination} onPage={setPage} />
    </>
  );
}
