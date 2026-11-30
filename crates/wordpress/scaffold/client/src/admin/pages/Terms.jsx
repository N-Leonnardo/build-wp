import { useEffect, useState } from 'react';
import { useParams } from 'react-router-dom';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';

export default function Terms() {
  const { taxonomy } = useParams();
  const { schema } = useAdmin();
  const info = schema.taxonomies.find((t) => t.slug === taxonomy);
  const [items, setItems] = useState([]);
  const [editing, setEditing] = useState(null);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  const load = () => {
    setLoading(true);
    return api(`/api/admin/terms?taxonomy=${encodeURIComponent(taxonomy)}`).then((r) => setItems(r.items)).catch((e) => setError(e.message)).finally(() => setLoading(false));
  };
  useEffect(() => {
    setEditing(null);
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [taxonomy]);

  const save = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    const body = { taxonomy, name: f.get('name'), slug: f.get('slug') || undefined, description: f.get('description') ?? '', parent: f.get('parent') || null };
    setError('');
    setSaving(true);
    try {
      if (editing?._id) await api(`/api/admin/terms/${editing._id}`, { method: 'PUT', body });
      else await api('/api/admin/terms', { method: 'POST', body });
      setEditing(null);
      e.target.reset();
      load();
    } catch (err) {
      setError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const remove = async (t) => {
    if (!window.confirm(`Delete “${t.name}”? Items keep existing; they just lose this term.`)) return;
    await api(`/api/admin/terms/${t._id}`, { method: 'DELETE' }).catch((err) => setError(err.message));
    load();
  };

  if (!info) return <p>Unknown taxonomy.</p>;
  const byId = Object.fromEntries(items.map((t) => [t._id, t]));
  return (
    <div className="adm-split">
      <form key={editing?._id ?? 'new'} className="adm-card adm-form" onSubmit={save}>
        <h2>{editing ? `Edit ${info.singular ?? 'term'}` : `Add ${info.singular ?? 'term'}`}</h2>
        <label>
          Name <input name="name" required defaultValue={editing?.name ?? ''} />
        </label>
        <label>
          Slug <input name="slug" defaultValue={editing?.slug ?? ''} placeholder="from the name" />
        </label>
        {info.hierarchical && (
          <label>
            Parent
            <select name="parent" defaultValue={editing?.parent ?? ''}>
              <option value="">(none)</option>
              {items
                .filter((t) => t._id !== editing?._id)
                .map((t) => (
                  <option key={t._id} value={t._id}>
                    {t.name}
                  </option>
                ))}
            </select>
          </label>
        )}
        <label>
          Description <textarea name="description" rows={3} defaultValue={editing?.description ?? ''} />
        </label>
        {error && <p className="adm-error" role="alert">{error}</p>}
        <div className="adm-row">
          <button className="adm-primary" type="submit" disabled={saving}>
            {saving ? 'Saving…' : editing ? 'Save' : 'Add'}
          </button>
          {editing && (
            <button type="button" onClick={() => setEditing(null)}>
              Cancel
            </button>
          )}
        </div>
      </form>
      <div>
        <h1>{info.label}</h1>
        {loading && <p role="status">Loading terms…</p>}
        <div className="adm-table-wrap">
        <table className="adm-table">
          <thead>
            <tr>
              <th>Name</th>
              <th>Slug</th>
              {info.hierarchical && <th>Parent</th>}
              <th>Count</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {!loading && items.length === 0 && <tr><td colSpan={info.hierarchical ? 5 : 4} className="adm-empty">No terms yet. Create one to organize your content.</td></tr>}
            {items.map((t) => (
              <tr key={t._id}>
                <td>
                  <button type="button" className="adm-link" onClick={() => setEditing(t)}>
                    {t.name}
                  </button>
                </td>
                <td>
                  <a href={t.path} target="_blank" rel="noreferrer">
                    {t.slug}
                  </a>
                </td>
                {info.hierarchical && <td>{byId[t.parent]?.name ?? ''}</td>}
                <td>{t.count}</td>
                <td>
                  <button type="button" className="adm-link adm-danger" onClick={() => remove(t)}>
                    Delete
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        </div>
      </div>
    </div>
  );
}
