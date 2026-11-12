import { lazy } from 'react';
import { pages } from './pages/index.js';

// The site's pages, rebuilt as React pages (see ./pages/). Each is its own chunk, loaded when
// it's visited; addresses match with or without the trailing slash. The posts page also answers
// /page/2/ and so on.
const entries = pages.map((p) => ({ ...p, key: trim(p.path), Component: lazy(p.load) }));

function trim(path) {
  const p = String(path ?? '/').split('?')[0];
  return p === '/' ? '/' : p.replace(/\/+$/, '');
}

/// The page at this address, and which page of a list it asks for.
export function findPage(pathname) {
  const key = trim(pathname);
  const exact = entries.find((e) => e.key === key);
  if (exact) return { entry: exact, page: 1 };
  const paged = key.match(/^(.*)\/page\/(\d+)$/);
  if (paged) {
    const base = paged[1] || '/';
    const entry = entries.find((e) => e.paged && e.key === base);
    if (entry) return { entry, page: Number(paged[2]) };
  }
  return null;
}
