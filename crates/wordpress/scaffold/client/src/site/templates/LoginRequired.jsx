import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { api } from '../../shared/api.js';
import Layout from '../components/Layout.jsx';
import { useSite } from '../SiteContext.jsx';

// Members-only content: sign in (or sign up, when the site allows it) to see it.
export default function LoginRequired({ data }) {
  const { site, setUser } = useSite();
  const navigate = useNavigate();
  const [mode, setMode] = useState('login');
  const [error, setError] = useState('');
  const submit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    setError('');
    try {
      const body = { email: f.get('email'), password: f.get('password'), ...(mode === 'register' ? { name: f.get('name') } : {}) };
      const r = await api(mode === 'register' ? '/api/auth/register' : '/api/auth/login', { method: 'POST', body });
      setUser(r.user);
      navigate(0);
    } catch (err) {
      setError(err.message);
    }
  };
  return (
    <Layout>
      <section className="members-only">
        <h1>{data?.title}</h1>
        <p>This content is for members. {mode === 'login' ? 'Sign in to continue.' : 'Create an account to continue.'}</p>
        <form onSubmit={submit} className="members-form">
          {mode === 'register' && (
            <label>
              Name <input name="name" required autoComplete="name" />
            </label>
          )}
          <label>
            Email <input name="email" type="email" required autoComplete="email" />
          </label>
          <label>
            Password <input name="password" type="password" required minLength={mode === 'register' ? 10 : 1} autoComplete={mode === 'register' ? 'new-password' : 'current-password'} />
          </label>
          {error && <p role="alert">{error}</p>}
          <button type="submit">{mode === 'register' ? 'Create account' : 'Sign in'}</button>
        </form>
        {site?.usersCanRegister && (
          <button type="button" className="link" onClick={() => setMode(mode === 'login' ? 'register' : 'login')}>
            {mode === 'login' ? 'New here? Create an account' : 'Have an account? Sign in'}
          </button>
        )}
      </section>
    </Layout>
  );
}
