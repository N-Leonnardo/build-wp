import { useEffect, useState } from 'react';
import { Link, useParams } from 'react-router-dom';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';
import Pager from '../components/Pager.jsx';

const STATUSES = ['any', 'publish', 'draft', 'pending', 'private', 'trash'];

export default function ContentList() {
  const { type } = useParams();
  const { schema } = useAdmin();
  const info = schema.types.find((t) => t.slug === type);
  const [status, setStatus] = useState('any');
  const [search, setSearch] = useState('');
  const [page, setPage] = useState(1);
  const [result, setResult] = useState(null);
  const [error, setError] = useState('');

  const load = () =>
    api(`/api/admin/content?${new URLSearchParams({ type, status, page, ...(search ? { search } : {}) })}`)
      .then(setResult)
      .catch((e) => setError(e.message));

  useEffect(() => {
    setResult(null);
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [type, status, page]);

  const remove = async (item) => {
    const permanent = item.status === 'trash';
    if (!window.confirm(permanent ? `Delete “${item.title}” permanently?` : `Move “${item.title}” to the trash?`)) return;
    await api(`/api/admin/content/${item._id}`, { method: 'DELETE' }).catch((e) => setError(e.message));
    load();
  };

  if (!info) return <p>Unknown content type.</p>;
  return (
    <>
      <div className="adm-head">
        <h1>{info.label}</h1>
        <Link className="adm-primary" to={`/content/${type}/new`}>
          Add {info.singular ?? 'new'}
        </Link>
      </div>
      <div className="adm-toolbar">
        <select aria-label="Filter by content status" value={status} onChange={(e) => (setStatus(e.target.value), setPage(1))}>
          {STATUSES.map((s) => (
            <option key={s} value={s}>
              {s === 'any' ? 'All' : s}
            </option>
          ))}
        </select>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setPage(1);
            load();
          }}
        >
          <input type="search" aria-label="Search content titles" placeholder="Search titles" value={search} onChange={(e) => setSearch(e.target.value)} />
        </form>
      </div>
      {error && <p className="adm-error" role="alert">{error} <button type="button" onClick={() => { setError(''); load(); }}>Try again</button></p>}
      {!result ? (
        !error && <p role="status">Loading content…</p>
      ) : (
        <div className="adm-table-wrap"><table className="adm-table">
          <thead>
            <tr>
              <th>Title</th>
              <th>Status</th>
              <th>Address</th>
              <th>Date</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {result.items.map((item) => (
              <tr key={item._id}>
                <td>
                  <Link to={`/content/${type}/${item._id}`}>{item.title || '(no title)'}</Link>
                </td>
                <td>
                  <span className={`adm-badge adm-${item.status}`}>{item.status}</span>
                </td>
                <td>
                  {item.status === 'publish' ? (
                    <a href={item.path} target="_blank" rel="noreferrer">
                      {item.path}
                    </a>
                  ) : (
                    <code>{item.path}</code>
                  )}
                </td>
                <td>{new Date(item.publishedAt ?? item.updatedAt).toLocaleDateString()}</td>
                <td>
                  <button type="button" className="adm-link adm-danger" onClick={() => remove(item)}>
                    {item.status === 'trash' ? 'Delete' : 'Trash'}
                  </button>
                </td>
              </tr>
            ))}
            {result.items.length === 0 && (
              <tr>
                <td colSpan={5}>Nothing here yet.</td>
              </tr>
            )}
          </tbody>
        </table></div>
      )}
      <Pager pagination={result?.pagination} onPage={setPage} />
    </>
  );
}
