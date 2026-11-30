import { useEffect, useState } from 'react';
import { useNavigate, useParams } from 'react-router-dom';
import { api } from '../../shared/api.js';
import { can, useAdmin } from '../context.js';
import FieldInput from '../components/FieldInput.jsx';
import MediaPicker from '../components/MediaPicker.jsx';
import RichText from '../components/RichText.jsx';

const EMPTY = { title: '', slug: '', status: 'draft', content: '', excerpt: '', parent: null, menuOrder: 0, template: '', fields: {}, featuredMedia: null, terms: [], commentStatus: 'closed', visibility: 'public', seo: {} };

// One item of any type: title, address, content, the type's custom fields, the page template's
// editable fields, image, terms, parent, visibility and comments, as the schema describes them.
export default function ContentEdit() {
  const { type, id } = useParams();
  const navigate = useNavigate();
  const { schema, user } = useAdmin();
  const info = schema.types.find((t) => t.slug === type);
  const supports = new Set(info?.supports ?? ['title', 'editor']);
  const [doc, setDoc] = useState(id ? null : { ...EMPTY, commentStatus: supports.has('comments') ? 'open' : 'closed' });
  const [featured, setFeatured] = useState(null);
  const [termsByTax, setTermsByTax] = useState({});
  const [parents, setParents] = useState([]);
  const [message, setMessage] = useState('');
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!id) return;
    api(`/api/admin/content/${id}`)
      .then((d) => {
        setDoc({ ...EMPTY, ...d, terms: (d.terms ?? []).map(String), parent: d.parent ? String(d.parent) : null, featuredMedia: d.featuredMedia ? String(d.featuredMedia) : null });
        setFeatured(d.featuredMediaItem);
      })
      .catch((e) => setMessage(e.message));
  }, [id]);

  useEffect(() => {
    for (const tax of info?.taxonomies ?? []) {
      api(`/api/admin/terms?taxonomy=${encodeURIComponent(tax)}`)
        .then((r) => setTermsByTax((all) => ({ ...all, [tax]: r.items })))
        .catch(() => {});
    }
    if (info?.hierarchical) api(`/api/admin/content?type=${type}&perPage=200`).then((r) => setParents(r.items)).catch(() => {});
  }, [info, type]);

  if (!info) return <p>Unknown content type.</p>;
  if (!doc) return <p role={message ? 'alert' : 'status'} className={message ? 'adm-error' : ''}>{message || 'Loading content…'}</p>;

  const set = (patch) => setDoc((d) => ({ ...d, ...patch }));
  const setField = (name, value) => setDoc((d) => ({ ...d, fields: { ...d.fields, [name]: value } }));
  const templateFields = schema.pageTemplates?.[doc.template || 'default']?.fields ?? [];

  const save = async (status) => {
    setSaving(true);
    setMessage('');
    const body = { type, title: doc.title, slug: doc.slug, status: status ?? doc.status, content: doc.content, excerpt: doc.excerpt, parent: doc.parent || null, menuOrder: Number(doc.menuOrder) || 0, template: doc.template, fields: doc.fields, featuredMedia: doc.featuredMedia || null, terms: doc.terms, commentStatus: doc.commentStatus, visibility: doc.visibility, seo: doc.seo };
    try {
      const saved = id ? await api(`/api/admin/content/${id}`, { method: 'PUT', body }) : await api('/api/admin/content', { method: 'POST', body });
      setDoc((d) => ({ ...d, ...saved, terms: (saved.terms ?? []).map(String), parent: saved.parent ? String(saved.parent) : null, featuredMedia: saved.featuredMedia ? String(saved.featuredMedia) : null }));
      setMessage('Saved.');
      if (!id) navigate(`/content/${type}/${saved._id}`, { replace: true });
    } catch (e) {
      setMessage(e.body?.details?.map((d) => `${d.path}: ${d.message}`).join('; ') || e.message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <form
      className="adm-edit"
      onSubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <div className="adm-edit-main">
        <h1>{id ? `Edit ${info.singular}` : `New ${info.singular}`}</h1>
        <label>Canonical content title<input className="adm-title" placeholder="Title" value={doc.title} onChange={(e) => set({ title: e.target.value })} required /></label>
        {doc.postTitle && <p className="adm-inline">Imported title: {doc.postTitle}. Custom-field headings below stay independent.</p>}
        <label className="adm-inline">
          Address slug <input value={doc.slug} onChange={(e) => set({ slug: e.target.value })} placeholder="from the title" />
          {doc.path && (
            <a href={`${doc.path}${doc.status === 'publish' ? '' : `${doc.path.includes('?') ? '&' : '?'}preview=true`}`} target="_blank" rel="noreferrer">
              {doc.path}
            </a>
          )}
        </label>
        {supports.has('editor') && <RichText value={doc.content} onChange={(content) => set({ content })} />}
        {supports.has('excerpt') && (
          <div className="adm-field">
            <span>Excerpt</span>
            <RichText value={doc.excerpt} onChange={(excerpt) => set({ excerpt })} compact />
          </div>
        )}
        {[...(info.fields ?? []), ...templateFields].length > 0 && (
          <fieldset className="adm-fields">
            <legend>Fields</legend>
            {[...(info.fields ?? []), ...templateFields].map((f) => (
              <FieldInput key={f.name} field={f} value={doc.fields?.[f.name]} onChange={(v) => setField(f.name, v)} />
            ))}
          </fieldset>
        )}
        <fieldset className="adm-fields">
          <legend>Search engines</legend>
          <label>
            Title <input value={doc.seo?.title ?? ''} onChange={(e) => set({ seo: { ...doc.seo, title: e.target.value } })} />
          </label>
          <label>
            Description <textarea rows={2} value={doc.seo?.description ?? ''} onChange={(e) => set({ seo: { ...doc.seo, description: e.target.value } })} />
          </label>
        </fieldset>
      </div>
      <aside className="adm-edit-side">
        <div className="adm-card">
          <label>
            Status
            <select value={doc.status} onChange={(e) => set({ status: e.target.value })}>
              {['draft', 'pending', 'publish', 'private'].map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
          </label>
          <label>
            Visibility
            <select value={doc.visibility} onChange={(e) => set({ visibility: e.target.value })}>
              <option value="public">Everyone</option>
              <option value="members">Members only</option>
            </select>
          </label>
          {message && <p role={message === 'Saved.' ? 'status' : 'alert'} className={message === 'Saved.' ? 'adm-ok' : 'adm-error'}>{message}</p>}
          <div className="adm-row">
            <button type="submit" disabled={saving}>
              Save
            </button>
            {doc.status !== 'publish' && (
              <button type="button" className="adm-primary" disabled={saving} onClick={() => save('publish')}>
                Publish
              </button>
            )}
          </div>
        </div>
        {(info.hierarchical || type === 'page') && (
          <div className="adm-card">
            {info.hierarchical && (
              <label>
                Parent
                <select value={doc.parent ?? ''} onChange={(e) => set({ parent: e.target.value || null })}>
                  <option value="">(none)</option>
                  {parents
                    .filter((p) => p._id !== id)
                    .map((p) => (
                      <option key={p._id} value={p._id}>
                        {p.title}
                      </option>
                    ))}
                </select>
              </label>
            )}
            {supports.has('templates') && Object.keys(schema.pageTemplates ?? {}).length > 1 && (
              <label>
                Template
                <select value={doc.template || 'default'} onChange={(e) => set({ template: e.target.value === 'default' ? '' : e.target.value })}>
                  {Object.entries(schema.pageTemplates).map(([key, t]) => (
                    <option key={key} value={key}>
                      {t.label ?? key}
                    </option>
                  ))}
                </select>
              </label>
            )}
            <label>
              Order <input type="number" value={doc.menuOrder ?? 0} onChange={(e) => set({ menuOrder: e.target.value })} />
            </label>
          </div>
        )}
        {supports.has('thumbnail') && (
          <div className="adm-card">
            <strong>Featured image</strong>
            <MediaPicker
              value={featured}
              onChange={(m) => {
                setFeatured(m);
                set({ featuredMedia: m?._id ?? null });
              }}
            />
          </div>
        )}
        {(info.taxonomies ?? []).map((tax) => {
          const taxInfo = schema.taxonomies.find((t) => t.slug === tax);
          if (!taxInfo) return null;
          return (
            <div key={tax} className="adm-card adm-terms">
              <strong>{taxInfo.label}</strong>
              {(termsByTax[tax] ?? []).map((t) => (
                <label key={t._id} className="adm-check">
                  <input
                    type="checkbox"
                    checked={doc.terms.includes(String(t._id))}
                    onChange={(e) => set({ terms: e.target.checked ? [...doc.terms, String(t._id)] : doc.terms.filter((x) => x !== String(t._id)) })}
                  />
                  {t.name}
                </label>
              ))}
              {can(user, 'editor') && (termsByTax[tax] ?? []).length === 0 && <small>No terms yet.</small>}
            </div>
          );
        })}
        {supports.has('comments') && (
          <div className="adm-card">
            <label className="adm-check">
              <input type="checkbox" checked={doc.commentStatus === 'open'} onChange={(e) => set({ commentStatus: e.target.checked ? 'open' : 'closed' })} /> Allow comments
            </label>
          </div>
        )}
      </aside>
    </form>
  );
}
