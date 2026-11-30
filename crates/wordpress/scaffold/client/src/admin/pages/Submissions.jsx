import { useEffect, useState } from 'react';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';
import Pager from '../components/Pager.jsx';

export default function Submissions() {
  const { refreshCounts } = useAdmin();
  const [forms, setForms] = useState([]);
  const [form, setForm] = useState('');
  const [page, setPage] = useState(1);
  const [result, setResult] = useState(null);
  const [open, setOpen] = useState(null);
  const [error, setError] = useState('');

  useEffect(() => {
    api('/api/admin/forms').then((r) => setForms(r.items)).catch((e) => setError(e.message));
  }, []);
  const load = () => api(`/api/admin/submissions?${new URLSearchParams({ page, ...(form ? { form } : {}) })}`).then(setResult).catch((e) => setError(e.message));
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [form, page]);

  const view = async (s) => {
    setOpen(await api(`/api/admin/submissions/${s._id}`).catch((e) => setError(e.message)));
    load();
    refreshCounts?.();
  };
  const remove = async (s) => {
    if (!window.confirm('Delete this submission?')) return;
    await api(`/api/admin/submissions/${s._id}`, { method: 'DELETE' }).catch((e) => setError(e.message));
    setOpen(null);
    load();
  };

  return (
    <>
      <div className="adm-head">
        <h1>Form submissions</h1>
        {form && (
          <a className="adm-primary" href={`/api/admin/submissions/export.csv?form=${form}`}>
            Export CSV
          </a>
        )}
      </div>
      <div className="adm-toolbar">
        <select aria-label="Filter submissions by form" value={form} onChange={(e) => (setForm(e.target.value), setPage(1))}>
          <option value="">All forms</option>
          {forms.map((f) => (
            <option key={f._id} value={f._id}>
              {f.title} {f.unread ? `(${f.unread} new)` : ''}
            </option>
          ))}
        </select>
      </div>
      {error && <p className="adm-error" role="alert">{error}</p>}
      {!result && !error && <p role="status">Loading form inbox…</p>}
      <div className="adm-split adm-split-right">
        <div className="adm-table-wrap"><table className="adm-table">
          <tbody>
            {result?.items.map((s) => (
              <tr key={s._id} className={s.read ? '' : 'adm-unread'}>
                <td>
                  <button type="button" className="adm-link" onClick={() => view(s)}>
                    {s.form?.title ?? 'Form'}
                  </button>
                </td>
                <td>{Object.values(s.data ?? {}).filter((v) => typeof v === 'string').slice(0, 2).join(' · ').slice(0, 80)}</td>
                <td className="adm-nowrap">{new Date(s.createdAt).toLocaleString()}</td>
              </tr>
            ))}
            {result?.items.length === 0 && (
              <tr>
                <td>No submissions yet.</td>
              </tr>
            )}
          </tbody>
        </table></div>
        {open && (
          <div className="adm-card">
            <h2>{open.form?.title}</h2>
            <dl className="adm-dl">
              {Object.entries(open.data ?? {}).map(([k, v]) => (
                <div key={k}>
                  <dt>{open.form?.fields?.find((f) => f.name === k)?.label || k}</dt>
                  <dd>{Array.isArray(v) ? v.join(', ') : String(v)}</dd>
                </div>
              ))}
            </dl>
            <small>
              {new Date(open.createdAt).toLocaleString()} {open.page && `· from ${open.page}`}
            </small>
            <div className="adm-row">
              <button type="button" className="adm-link adm-danger" onClick={() => remove(open)}>
                Delete
              </button>
            </div>
          </div>
        )}
      </div>
      <Pager pagination={result?.pagination} onPage={setPage} />
    </>
  );
}
