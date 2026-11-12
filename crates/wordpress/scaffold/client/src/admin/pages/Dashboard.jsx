import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';

export default function Dashboard() {
  const { schema, user } = useAdmin();
  const [stats, setStats] = useState(null);
  useEffect(() => {
    api('/api/admin/stats').then(setStats).catch(() => {});
  }, []);
  return (
    <>
      <h1>Dashboard</h1>
      <p>Welcome, {user.name}.</p>
      <div className="adm-grid">
        {schema.types.map((t) => {
          const c = stats?.content?.[t.slug] ?? {};
          return (
            <Link key={t.slug} to={`/content/${t.slug}`} className="adm-card adm-stat">
              <strong>{c.publish ?? 0}</strong>
              <span>{t.label} published</span>
              {(c.draft ?? 0) > 0 && <small>{c.draft} drafts</small>}
            </Link>
          );
        })}
        <Link to="/comments" className="adm-card adm-stat">
          <strong>{stats?.pendingComments ?? 0}</strong>
          <span>comments waiting</span>
        </Link>
        <Link to="/submissions" className="adm-card adm-stat">
          <strong>{stats?.unreadSubmissions ?? 0}</strong>
          <span>unread form submissions</span>
        </Link>
        <Link to="/media" className="adm-card adm-stat">
          <strong>{stats?.media ?? 0}</strong>
          <span>media files</span>
        </Link>
      </div>
    </>
  );
}
