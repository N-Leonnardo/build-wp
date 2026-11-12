import { useState } from 'react';
import { api } from '../../shared/api.js';

// The first visit: the site has no admin yet, so this makes one.
export default function Setup({ onDone }) {
  const [error, setError] = useState('');
  const submit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    if (f.get('password') !== f.get('confirm')) return setError("The passwords don't match.");
    try {
      await api('/api/admin/setup', { method: 'POST', body: { name: f.get('name'), email: f.get('email'), password: f.get('password') } });
      onDone();
    } catch (err) {
      setError(err.body?.details?.[0]?.message ?? err.message);
    }
  };
  return (
    <div className="adm-center">
      <form className="adm-card adm-form" onSubmit={submit}>
        <h1>Welcome</h1>
        <p>Create the admin account for this site.</p>
        <label>
          Name <input name="name" required autoComplete="name" />
        </label>
        <label>
          Email <input name="email" type="email" required autoComplete="email" />
        </label>
        <label>
          Password <input name="password" type="password" required minLength={12} autoComplete="new-password" />
        </label>
        <label>
          Repeat the password <input name="confirm" type="password" required minLength={12} autoComplete="new-password" />
        </label>
        {error && <p className="adm-error">{error}</p>}
        <button className="adm-primary" type="submit">
          Create admin account
        </button>
      </form>
    </div>
  );
}
