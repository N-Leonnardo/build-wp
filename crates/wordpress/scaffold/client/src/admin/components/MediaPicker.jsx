import { useEffect, useState } from 'react';
import { api } from '../../shared/api.js';

// Choose an image from the media library, or upload one.
export default function MediaPicker({ value, onChange, label = 'Choose an image', open: startOpen = false, onClose }) {
  const [open, setOpen] = useState(startOpen);
  const [items, setItems] = useState([]);
  const [error, setError] = useState('');
  useEffect(() => {
    if (open) api('/api/admin/media?perPage=120').then((r) => setItems(r.items)).catch((e) => setError(e.message));
  }, [open]);
  const close = () => {
    setOpen(false);
    onClose?.();
  };
  const upload = async (file) => {
    if (!file) return;
    const form = new FormData();
    form.append('file', file);
    try {
      const m = await api('/api/admin/media', { method: 'POST', form });
      onChange(m);
      close();
    } catch (e) {
      setError(e.message);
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
        <div className="adm-modal" role="dialog" aria-modal="true" onClick={(e) => e.target === e.currentTarget && close()}>
          <div className="adm-modal-box">
            <div className="adm-head">
              <h2>Media</h2>
              <label className="adm-primary adm-upload">
                Upload <input type="file" accept="image/*,application/pdf,video/mp4,video/webm,audio/*" onChange={(e) => upload(e.target.files?.[0])} hidden />
              </label>
              <button type="button" onClick={close}>
                Close
              </button>
            </div>
            {error && <p className="adm-error">{error}</p>}
            <div className="adm-media-grid">
              {items.map((m) => (
                <button
                  type="button"
                  key={m._id}
                  className="adm-media-item"
                  onClick={() => {
                    onChange(m);
                    close();
                  }}
                >
                  {m.mimeType?.startsWith('image/') ? <img src={m.sizes?.thumbnail?.url ?? m.url} alt={m.alt ?? ''} loading="lazy" /> : <span>{m.filename}</span>}
                </button>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
