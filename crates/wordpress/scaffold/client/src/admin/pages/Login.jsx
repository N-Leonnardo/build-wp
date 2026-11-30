import { useState } from 'react';
import { api } from '../../shared/api.js';
import AuthLayout from '../components/AuthLayout.jsx';

export default function Login({ onDone, member }) {
  const [error, setError] = useState(member ? 'This account has no staff access. Sign in with an administrator, editor, or author account.' : '');
  const [busy, setBusy] = useState(false);
  const submit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    setBusy(true); setError('');
    try {
      await api('/api/auth/login', { method: 'POST', body: { email: f.get('email'), password: f.get('password') } });
      await onDone();
    } catch (err) { setError(err.message); }
    finally { setBusy(false); }
  };
  return <AuthLayout><form className="adm-form" onSubmit={submit} aria-busy={busy}>
    <span className="adm-eyebrow">WELCOME BACK</span><h2 className="adm-auth-title">Sign in to your workspace</h2><p className="adm-muted">Good things start with a little care. Let’s get to your website.</p>
    <label>Email address<input name="email" type="email" required autoComplete="username" maxLength={200} autoFocus /></label>
    <label>Password<input name="password" type="password" required autoComplete="current-password" maxLength={200} /></label>
    {error && <p className="adm-error" role="alert">{error}</p>}
    <button className="adm-primary" type="submit" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</button>
    <p className="adm-inline">Need access or a password reset? Contact your site administrator. WordPress passwords are not imported.</p>
  </form></AuthLayout>;
}
