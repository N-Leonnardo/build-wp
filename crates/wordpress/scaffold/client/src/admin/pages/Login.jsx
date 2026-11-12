import { useState } from 'react';
import { api } from '../../shared/api.js';

export default function Login({ onDone, member }) {
  const [error, setError] = useState(member ? 'This account has no access to the admin portal.' : '');
  const submit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    try {
      await api('/api/auth/login', { method: 'POST', body: { email: f.get('email'), password: f.get('password') } });
      onDone();
    } catch (err) {
      setError(err.message);
    }
  };
  return (
    <div className="adm-center">
      <form className="adm-card adm-form" onSubmit={submit}>
        <h1>Admin portal</h1>
        <label>
          Email <input name="email" type="email" required autoComplete="username" />
        </label>
        <label>
          Password <input name="password" type="password" required autoComplete="current-password" />
        </label>
        {error && <p className="adm-error">{error}</p>}
        <button className="adm-primary" type="submit">
          Sign in
        </button>
        <a href="/">← Back to the site</a>
      </form>
    </div>
  );
}
