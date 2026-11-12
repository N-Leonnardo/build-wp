import { useEffect, useState } from 'react';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';

const ROLES = ['admin', 'editor', 'author', 'member'];

export default function Users() {
  const { user: me } = useAdmin();
  const [items, setItems] = useState([]);
  const [message, setMessage] = useState('');
  const load = () => api('/api/admin/users').then((r) => setItems(r.items)).catch((e) => setMessage(e.message));
  useEffect(() => {
    load();
  }, []);

  const add = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    try {
      await api('/api/admin/users', { method: 'POST', body: { name: f.get('name'), email: f.get('email'), role: f.get('role'), password: f.get('password') } });
      e.target.reset();
      setMessage('User added.');
      load();
    } catch (err) {
      setMessage(err.body?.details?.[0]?.message ?? err.message);
    }
  };

  const update = async (u, patch) => {
    try {
      await api(`/api/admin/users/${u._id}`, { method: 'PUT', body: patch });
      load();
    } catch (err) {
      setMessage(err.message);
    }
  };

  const setPassword = (u) => {
    const password = window.prompt(`New password for ${u.email} (12+ characters)`);
    if (password) update(u, { password });
  };

  const remove = async (u) => {
    if (!window.confirm(`Delete ${u.email}?`)) return;
    await api(`/api/admin/users/${u._id}`, { method: 'DELETE' }).catch((err) => setMessage(err.message));
    load();
  };

  return (
    <div className="adm-split">
      <form className="adm-card adm-form" onSubmit={add}>
        <h2>Add a user</h2>
        <label>
          Name <input name="name" required />
        </label>
        <label>
          Email <input name="email" type="email" required />
        </label>
        <label>
          Role
          <select name="role" defaultValue="editor">
            {ROLES.map((r) => (
              <option key={r}>{r}</option>
            ))}
          </select>
        </label>
        <label>
          Password <input name="password" type="password" minLength={12} required autoComplete="new-password" />
        </label>
        <button className="adm-primary" type="submit">
          Add user
        </button>
        {message && <p>{message}</p>}
      </form>
      <div>
        <h1>Users</h1>
        <table className="adm-table">
          <thead>
            <tr>
              <th>Name</th>
              <th>Email</th>
              <th>Role</th>
              <th>Status</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {items.map((u) => (
              <tr key={u._id}>
                <td>{u.name}</td>
                <td>{u.email}</td>
                <td>
                  <select value={u.role} disabled={u._id === me.id} onChange={(e) => update(u, { role: e.target.value })}>
                    {ROLES.map((r) => (
                      <option key={r}>{r}</option>
                    ))}
                  </select>
                </td>
                <td>
                  <select value={u.status} disabled={u._id === me.id} onChange={(e) => update(u, { status: e.target.value })}>
                    <option value="active">active</option>
                    <option value="disabled">disabled</option>
                  </select>
                </td>
                <td className="adm-nowrap">
                  <button type="button" className="adm-link" onClick={() => setPassword(u)}>
                    Set password
                  </button>
                  {u._id !== me.id && (
                    <button type="button" className="adm-link adm-danger" onClick={() => remove(u)}>
                      Delete
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
