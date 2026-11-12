import { Suspense, useEffect, useState } from 'react';
import { useLocation } from 'react-router-dom';
import { api, ApiError } from '../shared/api.js';
import Loading from './components/Loading.jsx';
import { useSite } from './SiteContext.jsx';
import { pickTemplate } from './templates/index.js';

// Asks the server what this address is (template, content, body classes) and renders the
// template, whose code is loaded only when a page needs it.
export default function Resolver() {
  const location = useLocation();
  const { site } = useSite();
  const [state, setState] = useState({ loading: true });

  useEffect(() => {
    const ctrl = new AbortController();
    const params = new URLSearchParams(location.search);
    params.set('_path', location.pathname);
    setState((s) => ({ ...s, loading: true }));
    api(`/api/resolve?${params}`, { signal: ctrl.signal })
      .then((r) => setState({ loading: false, ...r }))
      .catch((e) => {
        if (e.name === 'AbortError') return;
        if (e instanceof ApiError && e.body?.template) setState({ loading: false, ...e.body });
        else setState({ loading: false, status: 500, template: 'index', fallbacks: ['error', 'index'], data: null, error: e.message });
      });
    return () => ctrl.abort();
  }, [location.pathname, location.search]);

  // WordPress's body classes keep the original CSS matching; the title and description follow.
  useEffect(() => {
    if (state.loading) return;
    document.body.className = state.bodyClass ?? '';
    const siteTitle = site?.title ?? '';
    document.title = state.template === 'front-page' || state.template === 'home' ? [siteTitle, site?.tagline].filter(Boolean).join(' – ') : [state.title, siteTitle].filter(Boolean).join(' – ');
    let meta = document.querySelector('meta[name="description"]');
    if (!meta) {
      meta = document.createElement('meta');
      meta.name = 'description';
      document.head.appendChild(meta);
    }
    meta.content = state.description ?? '';
  }, [state, site]);

  useEffect(() => {
    if (!location.hash) window.scrollTo(0, 0);
  }, [location.pathname, location.hash]);

  if (!state.template) return <Loading />;
  const Template = pickTemplate(state.fallbacks ?? [state.template]);
  return (
    <Suspense fallback={<Loading />}>
      <Template {...state} />
    </Suspense>
  );
}
