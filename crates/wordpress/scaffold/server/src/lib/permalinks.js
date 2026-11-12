// Addresses: the same permalinks WordPress used, so every old link keeps working. Imported items
// keep their original address; new and renamed ones get one from the type's pattern.
import { Content } from '../models/index.js';
import { schema, typeOf } from './schema.js';

const pad = (n) => String(n).padStart(2, '0');

export function normalisePath(p) {
  let path = String(p ?? '/').split('#')[0].split('?')[0];
  try {
    path = decodeURI(path);
  } catch {
    // Keep it as given.
  }
  if (!path.startsWith('/')) path = `/${path}`;
  return path.replace(/\/{2,}/g, '/');
}

/// The ways one address may be written (with and without the trailing slash).
export function pathVariants(p) {
  const path = normalisePath(p);
  if (path === '/') return ['/'];
  const bare = path.replace(/\/+$/, '');
  return [bare, `${bare}/`];
}

/// `/page/2/` at the end of an address: the address without it, and the page number.
export function splitPage(p) {
  const m = normalisePath(p).match(/^(.*?)\/page\/(\d+)\/?$/);
  if (!m) return { path: normalisePath(p), page: 1 };
  return { path: m[1] || '/', page: Math.max(1, Number(m[2])) };
}

async function parentChain(doc) {
  const slugs = [];
  let parentId = doc.parent;
  for (let depth = 0; parentId && depth < 20; depth += 1) {
    const parent = await Content.findById(parentId, { slug: 1, parent: 1 }).lean();
    if (!parent) break;
    slugs.unshift(parent.slug);
    parentId = parent.parent;
  }
  return slugs;
}

/// The address for an item of a type, from WordPress's permalink structure (posts) or the
/// type's prefix (pages and custom types), with parents for hierarchical types.
export async function computePath(doc, { permalinkStructure, frontPageId, termSlugs = [] } = {}) {
  if (frontPageId && String(doc._id) === String(frontPageId)) return '/';
  const type = typeOf(doc.type);
  const slug = doc.slug || String(doc._id);
  const trailing = (permalinkStructure ?? schema().site.permalinkStructure ?? '/%postname%/').endsWith('/') ? '/' : '';
  if (doc.type === 'post') {
    const structure = permalinkStructure ?? schema().site.permalinkStructure ?? '/%postname%/';
    if (!structure) return `/?p=${doc.wpId ?? doc._id}`;
    const date = new Date(doc.publishedAt ?? doc.createdAt ?? Date.now());
    const values = {
      '%year%': String(date.getUTCFullYear()),
      '%monthnum%': pad(date.getUTCMonth() + 1),
      '%day%': pad(date.getUTCDate()),
      '%hour%': pad(date.getUTCHours()),
      '%minute%': pad(date.getUTCMinutes()),
      '%second%': pad(date.getUTCSeconds()),
      '%postname%': slug,
      '%post_id%': String(doc.wpId ?? doc._id),
      '%category%': termSlugs[0] ?? 'uncategorized',
      '%author%': doc.authorSlug || 'admin',
    };
    return normalisePath(structure.replace(/%[a-z_]+%/g, (t) => values[t] ?? t));
  }
  const prefix = type?.pathPrefix && type.uniformPaths !== false ? type.pathPrefix : doc.type === 'page' ? '/' : `/${doc.type}/`;
  const parents = type?.hierarchical ? await parentChain(doc) : [];
  return normalisePath(`${prefix}/${[...parents, slug].join('/')}${trailing}`);
}

/// A slug not yet used by another item of the same type (and parent, for hierarchical types).
export async function uniqueSlug(base, doc) {
  const root = base || 'item';
  for (let n = 1; n < 500; n += 1) {
    const slug = n === 1 ? root : `${root}-${n}`;
    const clash = await Content.exists({ type: doc.type, slug, parent: doc.parent ?? null, _id: { $ne: doc._id } });
    if (!clash) return slug;
  }
  return `${root}-${Date.now()}`;
}
