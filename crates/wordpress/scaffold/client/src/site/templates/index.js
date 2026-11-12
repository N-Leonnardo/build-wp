import { lazy } from 'react';
import { siteTemplates } from './site.js';

// The templates content from the database is shown with, each its own chunk, loaded only when a
// page needs it. The server names the template (single-post, single-event…) and the hierarchy to
// fall back through. The site's own (one per example post) are listed in ./site.js; these are
// the fallbacks.
export const templates = {
  index: lazy(() => import('./Index.jsx')),
  singular: lazy(() => import('./Single.jsx')),
  single: lazy(() => import('./Single.jsx')),
  page: lazy(() => import('./Page.jsx')),
  archive: lazy(() => import('./Archive.jsx')),
  search: lazy(() => import('./Search.jsx')),
  404: lazy(() => import('./NotFound.jsx')),
  'login-required': lazy(() => import('./LoginRequired.jsx')),
  ...siteTemplates,
};

/// The first template in the hierarchy that exists.
export function pickTemplate(chain) {
  for (const name of chain ?? []) if (templates[name]) return templates[name];
  return templates.index;
}
