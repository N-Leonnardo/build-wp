import { useState } from 'react';
import { api } from '../../shared/api.js';
import AuthLayout from '../components/AuthLayout.jsx';

export default function Setup({ onDone }) {
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const submit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    if (f.get('password') !== f.get('confirm')) return setError('The passwords do not match.');
    setBusy(true); setError('');
    try {
      await api('/api/admin/setup', { method: 'POST', body: { name: f.get('name'), email: f.get('email'), password: f.get('password') } });
      await onDone();
    } catch (err) { setError(err.body?.details?.[0]?.message ?? err.message); }
    finally { setBusy(false); }
  };
  return <AuthLayout setup><form className="adm-form" onSubmit={submit} aria-busy={busy}>
    <span className="adm-eyebrow">FIRST THINGS FIRST</span><h2 className="adm-auth-title">Make yourself at home</h2><p className="adm-muted">Create the first administrator for this website. You can add your team from Users & access later.</p>
    <label>Your name<input name="name" required maxLength={100} autoComplete="name" autoFocus /></label>
    <label>Email address<input name="email" type="email" required maxLength={200} autoComplete="email" /></label>
    <label>Password<input name="password" type="password" required minLength={12} maxLength={200} autoComplete="new-password" aria-describedby="password-help" /></label>
    <small id="password-help" className="adm-inline">Use at least 12 characters. A unique passphrase works well.</small>
    <label>Confirm password<input name="confirm" type="password" required minLength={12} maxLength={200} autoComplete="new-password" /></label>
    {error && <p className="adm-error" role="alert">{error}</p>}
    <button className="adm-primary" type="submit" disabled={busy}>{busy ? 'Creating workspace…' : 'Create administrator'}</button>
    <p className="adm-inline">Set up privately before making this site publicly accessible. Imported content never creates login accounts.</p>
  </form></AuthLayout>;
}
