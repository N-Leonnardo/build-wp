import { useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';

/// Upload the JSON the Build WP Site Exporter WordPress plugin downloads, and load it.
export default function ImportData() {
  const { reload, refreshCounts } = useAdmin();
  const [file, setFile] = useState(null);
  const [update, setUpdate] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [result, setResult] = useState(null);

  const submit = async (e) => {
    e.preventDefault();
    if (!file) return;
    setBusy(true);
    setError('');
    setResult(null);
    try {
      const form = new FormData();
      form.append('update', update ? 'true' : 'false');
      form.append('file', file);
      setResult(await api('/api/admin/import', { method: 'POST', form }));
      refreshCounts();
      await reload();
    } catch (err) {
      setError(err.status === 400 && err.message === 'The file is too large.' ? 'The file is larger than 64 MB. Export again, or import it with Build WP desktop.' : err.message);
    } finally {
      setBusy(false);
    }
  };

  const counts = result?.counts ?? {};
  const content = Object.entries(counts).filter(([k]) => k.startsWith('content:'));
  return (
    <form className="adm-form" onSubmit={submit}>
      <div>
        <span className="adm-eyebrow">BRING YOUR CONTENT</span>
        <h1>Import WordPress data</h1>
        <p className="adm-muted">
          In WordPress, open <strong>Tools → Build WP Export</strong> and click <strong>Export JSON</strong>. Upload that file here to load its pages, posts, terms, media details and menus.
        </p>
      </div>
      <div className="adm-card">
        <label>
          Export file (.json, up to 64 MB)
          <input type="file" accept="application/json,.json" disabled={busy} onChange={(e) => { setFile(e.target.files?.[0] ?? null); setResult(null); setError(''); }} />
        </label>
        <label className="adm-check">
          <input type="checkbox" checked={update} disabled={busy} onChange={(e) => setUpdate(e.target.checked)} /> Overwrite items already here with the file's version (otherwise your edits are kept and only new items are added)
        </label>
        <p className="adm-inline">Picture and video files aren't inside the export: copy WordPress's <code>wp-content/uploads</code> folder into the server's uploads folder for them to show. Login accounts are never imported.</p>
        <button className="adm-primary" type="submit" disabled={!file || busy}>{busy ? 'Importing… this can take a minute' : 'Import'}</button>
      </div>
      {error && <p className="adm-error" role="alert">Import failed: {error}</p>}
      {result && (
        <div className="adm-card" role="status">
          <h2>Imported</h2>
          <ul>
            {content.map(([k, n]) => <li key={k}>{n} {k.slice('content:'.length)}</li>)}
            {counts.terms > 0 && <li>{counts.terms} terms</li>}
            {counts.media > 0 && <li>{counts.media} media items</li>}
            {counts.menus > 0 && <li>{counts.menus} menus</li>}
          </ul>
          <p className="adm-muted">{result.update ? 'Existing items were updated from the file.' : 'Items that were already here kept their current version.'}</p>
          {result.skippedTypes?.length > 0 && <p className="adm-error">Not loaded (this site has no such content type): {result.skippedTypes.join(', ')}.</p>}
          {result.missingUploads > 0 && <p className="adm-error">{result.missingUploads} media files aren't on this server yet. Copy WordPress's wp-content/uploads into the server's uploads folder.</p>}
          <Link to="/">Back to the overview →</Link>
        </div>
      )}
    </form>
  );
}
