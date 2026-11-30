import { lazy } from 'react';
import { pages } from './pages/index.js';

// Selected pages, each its own chunk. Queries identify distinct routes (especially plain
// WordPress permalinks); the posts page also answers /page/2/ and ?paged=2.
const entries = pages.map((p) => ({ ...p, key: address(p.path, '', p.paged)?.key, Component: lazy(p.load) }));

function positivePage(value) {
  return /^\d+$/.test(value) && Number.isSafeInteger(Number(value)) && Number(value) > 0;
}

function address(path, search, paged) {
  const [pathname, ...searchParts] = String(path ?? '/').split('?');
  const ownSearch = searchParts.join('?');
  let key = pathname;
  try { key = decodeURI(key); } catch { /* Keep malformed escapes as given. */ }
  key = key.replace(/\/{2,}/g, '/').replace(/\/+$/, '') || '/';
  const params = new URLSearchParams(search || ownSearch);
  let page = 1;
  if (paged) {
    const suffix = key.match(/^(.*?)\/page\/(\d+)$/);
    if (suffix) {
      if (!positivePage(suffix[2])) return null;
      key = suffix[1] || '/';
      page = Number(suffix[2]);
    }
    for (const name of ['page', 'paged']) {
      if (params.getAll(name).some((value) => !positivePage(value))) return null;
    }
    page = Number(params.get('paged') ?? params.get('page') ?? page);
    params.delete('page');
    params.delete('paged');
  }
  params.sort();
  const query = params.toString();
  return { key: key + (query ? `?${query}` : ''), page };
}

/// The page at this address, and which page of a list it asks for.
export function findPage(pathname, search = '') {
  for (const entry of entries) {
    const requested = address(pathname, search, entry.paged);
    if (requested && requested.key === entry.key) return { entry, page: requested.page };
  }
  return null;
}
