import { lazy } from 'react';

// One template per WordPress template, each its own chunk, loaded only when a page needs it.
// The server names the template (single-product, page-template-landing, taxonomy-venue…) and
// the hierarchy to fall back through; add a template here under the name the server gives
// (see .build-wp/routes.json for every name this site uses).
export const templates = {
  index: lazy(() => import('./Index.jsx')),
  singular: lazy(() => import('./Single.jsx')),
  single: lazy(() => import('./Single.jsx')),
  page: lazy(() => import('./Page.jsx')),
  archive: lazy(() => import('./Archive.jsx')),
  search: lazy(() => import('./Search.jsx')),
  404: lazy(() => import('./NotFound.jsx')),
  'login-required': lazy(() => import('./LoginRequired.jsx')),
};

/// The first template in the hierarchy that exists.
export function pickTemplate(chain) {
  for (const name of chain ?? []) if (templates[name]) return templates[name];
  return templates.index;
}
