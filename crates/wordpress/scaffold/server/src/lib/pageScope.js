// Public page routes selected for this rebuild. This is a generated routing contract, not an
// approval receipt or a filter on the imported database/admin API. No file means legacy routing;
// an unreadable, invalid or unsupported file permits no Page/home routes. Posts and archives
// remain dynamic. Docker already carries this file with the rest of content/.
import fs from 'node:fs';
import path from 'node:path';
import { config } from '../config.js';
import { normalisePath } from './permalinks.js';

const MAX_BYTES = 4 * 1024 * 1024;
const DENY = Object.freeze({ version: 1, pages: [] });

function addressKey(rawPath, query, paged) {
  if (typeof rawPath !== 'string' || rawPath.length > 8192 || !rawPath.startsWith('/') || rawPath.startsWith('//') || /[\\\s#\u0000-\u001f]/.test(rawPath)) return null;
  const [pathname, ...searchParts] = rawPath.split('?');
  const search = searchParts.join('?');
  let pathnameKey = normalisePath(pathname).replace(/\/+$/, '') || '/';
  if (pathnameKey.split('/').some((part) => part === '.' || part === '..')) return null;
  const params = new URLSearchParams(search);
  for (const [key, value] of Object.entries(query)) {
    if (typeof value !== 'string' && typeof value !== 'number') return null;
    params.set(key, String(value));
  }
  if (paged) {
    const suffix = pathnameKey.match(/^(.*?)\/page\/(\d+)$/);
    if (suffix) {
      if (!positivePage(suffix[2])) return null;
      pathnameKey = suffix[1] || '/';
    }
    for (const key of ['page', 'paged']) {
      if (params.getAll(key).some((value) => !positivePage(value))) return null;
      params.delete(key);
    }
  }
  // Query parameters are part of the address: / never implicitly approves /?page_id=12,
  // /?p=12 or /?s=... . Sorting only makes parameter order insignificant.
  params.sort();
  const searchKey = params.toString();
  return pathnameKey + (searchKey ? `?${searchKey}` : '');
}

function positivePage(value) {
  return /^\d+$/.test(value) && Number.isSafeInteger(Number(value)) && Number(value) > 0;
}

export function readPageScope() {
  let fd;
  try {
    // Nonblocking open prevents a non-file (for example a FIFO) from stalling the resolver.
    fd = fs.openSync(path.join(config.contentDir, 'page-scope.json'), fs.constants.O_RDONLY | fs.constants.O_NONBLOCK);
    const stat = fs.fstatSync(fd);
    if (!stat.isFile() || stat.size > MAX_BYTES) return DENY;
    // A bounded read, including a byte to detect a file that grew since stat().
    const buffer = Buffer.alloc(stat.size + 1);
    const length = fs.readSync(fd, buffer, 0, buffer.length, 0);
    if (length !== stat.size) return DENY;
    const scope = JSON.parse(buffer.toString('utf8', 0, length));
    if (scope?.version !== 1 || !Array.isArray(scope.pages) || scope.pages.length > 32_000) return DENY;
    if (!scope.pages.every((entry) => entry && typeof entry.paged === 'boolean' && addressKey(entry.path, {}, entry.paged) !== null)) return DENY;
    return scope;
  } catch (error) {
    if (error.code !== 'ENOENT') return DENY;
    try {
      // A dangling scope symlink is invalid, not the legacy absence of a scope file.
      fs.lstatSync(path.join(config.contentDir, 'page-scope.json'));
      return DENY;
    } catch (missing) {
      return missing.code === 'ENOENT' ? null : DENY;
    }
  } finally {
    if (fd !== undefined) fs.closeSync(fd);
  }
}

// Check the requested address, never just doc.path: otherwise a selected front page would
// accidentally permit every plain permalink at /?page_id=... . There is no staff/preview bypass.
export function allowsPage(scope, rawPath, query = {}) {
  if (scope === null) return true;
  return scope.pages.some((entry) => {
    const requested = addressKey(rawPath, query, entry.paged);
    return requested !== null && requested === addressKey(entry.path, {}, entry.paged);
  });
}