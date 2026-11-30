import { useEffect, useState } from 'react';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';
import Pager from '../components/Pager.jsx';

const TABS = ['pending', 'approved', 'spam', 'trash', 'all'];

// Comment moderation: comments wait in Pending until approved (Settings → "Comments wait for
// approval"); approved ones show on the site. Spam and Trash keep them out of sight.
export default function Comments() {
  const { refreshCounts } = useAdmin();
  const [status, setStatus] = useState('pending');
  const [page, setPage] = useState(1);
  const [result, setResult] = useState(null);
  const [error, setError] = useState('');
  const load = () => api(`/api/admin/comments?status=${status}&page=${page}`).then(setResult).catch((e) => setError(e.message));
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status, page]);

  const act = async (c, next) => {
    if (next === 'delete' && !window.confirm('Permanently delete this comment? This cannot be undone.')) return;
    await (next === 'delete' ? api(`/api/admin/comments/${c._id}`, { method: 'DELETE' }) : api(`/api/admin/comments/${c._id}`, { method: 'PUT', body: { status: next } })).catch((e) => setError(e.message));
    load();
    refreshCounts?.();
  };

  return (
    <>
      <h1>Comments</h1>
      <div className="adm-tabs">
        {TABS.map((t) => (
          <button key={t} type="button" aria-pressed={t === status} className={t === status ? 'is-active' : ''} onClick={() => (setStatus(t), setPage(1))}>
            {t}
          </button>
        ))}
      </div>
      {error && <p className="adm-error" role="alert">{error}</p>}
      {!result && !error && <p role="status">Loading comments…</p>}
      <div className="adm-table-wrap"><table className="adm-table">
        <tbody>
          {result?.items.map((c) => (
            <tr key={c._id}>
              <td className="adm-nowrap">
                <strong>{c.authorName}</strong>
                <br />
                <small>{c.authorEmail}</small>
              </td>
              <td>
                <div className="adm-comment" dangerouslySetInnerHTML={{ __html: c.content }} />
                <small>
                  on{' '}
                  <a href={c.post?.path} target="_blank" rel="noreferrer">
                    {c.post?.title}
                  </a>{' '}
                  · {new Date(c.createdAt).toLocaleString()}
                </small>
              </td>
              <td className="adm-nowrap">
                {c.status !== 'approved' && (
                  <button type="button" className="adm-link" onClick={() => act(c, 'approved')}>
                    Approve
                  </button>
                )}
                {c.status === 'approved' && (
                  <button type="button" className="adm-link" onClick={() => act(c, 'pending')}>
                    Unapprove
                  </button>
                )}
                {c.status !== 'spam' && (
                  <button type="button" className="adm-link" onClick={() => act(c, 'spam')}>
                    Spam
                  </button>
                )}
                {c.status !== 'trash' ? (
                  <button type="button" className="adm-link adm-danger" onClick={() => act(c, 'trash')}>
                    Trash
                  </button>
                ) : (
                  <button type="button" className="adm-link adm-danger" onClick={() => act(c, 'delete')}>
                    Delete
                  </button>
                )}
              </td>
            </tr>
          ))}
          {result?.items.length === 0 && (
            <tr>
              <td>No comments here.</td>
            </tr>
          )}
        </tbody>
      </table></div>
      <Pager pagination={result?.pagination} onPage={setPage} />
    </>
  );
}
