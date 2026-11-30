import { useEffect, useState } from 'react';
import { api } from '../../shared/api.js';
import Dialog from './Dialog.jsx';

// Choose an image from the media library, or upload one.
export default function MediaPicker({ value, onChange, label = 'Choose an image', open: startOpen = false, onClose }) {
  const [open, setOpen] = useState(startOpen);
  const [items, setItems] = useState([]);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const [uploading, setUploading] = useState(false);
  useEffect(() => {
    if (open) {
      setLoading(true); setError('');
      api('/api/admin/media?perPage=120').then((r) => setItems(r.items)).catch((e) => setError(e.message)).finally(() => setLoading(false));
    }
  }, [open]);
  const close = () => {
    setOpen(false);
    onClose?.();
  };
  const upload = async (file) => {
    if (!file) return;
    setUploading(true); setError('');
    const form = new FormData();
    form.append('file', file);
    try {
      const m = await api('/api/admin/media', { method: 'POST', form });
      onChange(m);
      close();
    } catch (e) {
      setError(e.message);
    } finally {
      setUploading(false);
    }
  };
  return (
    <div className="adm-picker">
      {!startOpen && (
        <>
          {value?.url && <img className="adm-preview" src={value.url} alt={value.alt ?? ''} />}
          <div className="adm-row">
            <button type="button" onClick={() => setOpen(true)}>
              {value?.url ? 'Change' : label}
            </button>
            {value?.url && (
              <button type="button" className="adm-link adm-danger" onClick={() => onChange(null)}>
                Remove
              </button>
            )}
          </div>
        </>
      )}
      {open && (
        <Dialog title="Media library" onClose={() => !uploading && close()}>
            <div className="adm-head">
              <label className="adm-field">{uploading ? 'Uploading…' : 'Upload a file'}<input type="file" disabled={uploading} accept="image/*,application/pdf,video/mp4,video/webm,audio/*" onChange={(e) => upload(e.target.files?.[0])} /></label>
            </div>
            {error && <p className="adm-error" role="alert">{error}</p>}
            {loading && <p role="status">Loading media…</p>}
            {!loading && !error && items.length === 0 && <p className="adm-empty">Your library is empty. Upload a file to begin.</p>}
            <div className="adm-media-grid">
              {items.map((m) => (
                <button
                  type="button"
                  key={m._id}
                  className="adm-media-item"
                  disabled={uploading}
                  aria-label={`Choose ${m.title || m.filename || 'media file'}`}
                  onClick={() => {
                    onChange(m);
                    close();
                  }}
                >
                  {m.mimeType?.startsWith('image/') ? <img src={m.sizes?.thumbnail?.url ?? m.url} alt={m.alt ?? ''} loading="lazy" /> : <span>{m.filename}</span>}
                </button>
              ))}
            </div>
        </Dialog>
      )}
    </div>
  );
}
