// Turns a Build WP Site Exporter v1 file (the JSON the WordPress plugin downloads) into the
// content files the seed reads (posts/<type>.json, terms/<taxonomy>.json, media.json…), so the
// admin portal can load it. Secret-looking keys are dropped; media bytes are not part of the
// export, so the files must already be in the uploads folder.
import fs from 'node:fs';
import path from 'node:path';

export const MAX_IMPORT_BYTES = 64 * 1024 * 1024;
const MAX_RECORDS = 100000;
const MAX_DEPTH = 40;
const SENSITIVE = /pass(word|wd)?|secret|token|session|cookie|credential|private.?key|api.?key|auth.?key|salt|activation.?key|nonce|smtp|authorization/i;
const RESERVED = new Set(['id', 'type', 'title', 'post_title', 'content', 'excerpt', 'acf', 'acf_raw', 'title_map', 'meta', 'status', 'slug', 'link', 'author', 'parent', 'terms', 'date', 'modified', 'featured_media', 'menu_order', 'template']);
const IDENT = /^[a-z0-9_-]{1,64}$/i;

export class ImportError extends Error {}

const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
/// PHP writes an empty associative array as [].
const asObject = (v) => (isObject(v) ? v : Array.isArray(v) && v.length === 0 ? {} : null);
const positiveId = (v) => Number.isSafeInteger(v) && v > 0;

function scrub(value, depth = 0) {
  if (depth > MAX_DEPTH) throw new ImportError('The export is nested too deeply.');
  if (Array.isArray(value)) return value.map((v) => scrub(v, depth + 1));
  if (!isObject(value)) return value;
  const out = {};
  for (const [k, v] of Object.entries(value)) if (!SENSITIVE.test(k)) out[k] = scrub(v, depth + 1);
  return out;
}

function list(source, key) {
  const v = source[key];
  if (v === undefined) return [];
  if (!Array.isArray(v)) throw new ImportError(`"${key}" must be a list.`);
  return v;
}

/// The plugin export, checked and split into the seed's files: { 'posts/page.json': [...], ... }.
export function toSeedFiles(raw) {
  if (!isObject(raw)) throw new ImportError('The file is not a JSON object. Upload the file the Build WP Site Exporter plugin downloaded.');
  if (raw.format !== 'build-wp' || raw.version !== 1) {
    throw new ImportError('This is not a Build WP Site Exporter v1 file (format "build-wp", version 1). Export again from WordPress: Tools → Build WP Export.');
  }
  const source = scrub(raw);
  if (!isObject(source.site)) throw new ImportError('The export has no "site" section. Export again from WordPress.');
  const total = ['posts', 'media', 'terms', 'users', 'acf_fields'].reduce((n, k) => n + list(source, k).length, 0);
  if (total > MAX_RECORDS) throw new ImportError(`The export has ${total} records; the limit is ${MAX_RECORDS}.`);

  const types = asObject(source.types) ?? {};
  const taxonomies = asObject(source.taxonomies) ?? {};
  const files = {};
  const posts = {};
  const terms = {};
  const postmeta = {};
  const media = [];
  const seen = new Set();

  for (const [index, entry] of list(source, 'posts').entries()) {
    if (!isObject(entry)) throw new ImportError(`Post #${index + 1} is not an object.`);
    if (!positiveId(entry.id)) throw new ImportError(`Post #${index + 1} has no valid id.`);
    if (seen.has(entry.id)) throw new ImportError(`Post id ${entry.id} appears twice.`);
    seen.add(entry.id);
    const kind = entry.type;
    if (typeof kind !== 'string' || !IDENT.test(kind)) throw new ImportError(`Post ${entry.id} has an invalid type.`);
    const item = { ...entry };
    for (const key of ['acf', 'acf_raw', 'meta', 'title_map', 'terms']) if (key in item) item[key] = asObject(item[key]) ?? {};
    if (kind === 'attachment') {
      media.push(item);
      continue;
    }
    for (const [tax, entries] of Object.entries(item.terms ?? {})) {
      if (!IDENT.test(tax) || !Array.isArray(entries)) throw new ImportError(`Post ${entry.id} has invalid terms for "${tax}".`);
      const base = taxonomies[tax]?.rest_base ?? tax;
      if (RESERVED.has(base)) throw new ImportError(`The taxonomy "${tax}" clashes with a built-in post field.`);
      const ids = [];
      for (const term of entries) {
        const id = isObject(term) ? term.id : term;
        if (!positiveId(id)) throw new ImportError(`Post ${entry.id} has an invalid term id.`);
        ids.push(id);
        if (isObject(term)) (terms[tax] ??= new Map()).set(id, term);
      }
      item[base] = ids;
    }
    postmeta[String(item.id)] = { ...(item.meta ?? {}), build_wp_import: { post_title: item.post_title ?? null, title_map: item.title_map ?? {}, acf_raw: item.acf_raw ?? null, terms: item.terms ?? null } };
    (posts[kind] ??= []).push(item);
  }

  for (const term of list(source, 'terms')) {
    if (!isObject(term) || !positiveId(term.id) || typeof term.taxonomy !== 'string' || !IDENT.test(term.taxonomy)) {
      throw new ImportError('A term is missing its id or taxonomy.');
    }
    for (const key of ['acf', 'acf_raw']) if (key in term) term[key] = asObject(term[key]) ?? {};
    (terms[term.taxonomy] ??= new Map()).set(term.id, term);
  }

  for (const m of list(source, 'media')) {
    if (!isObject(m) || !positiveId(m.id)) throw new ImportError('A media item is missing its id.');
    media.push(m);
  }
  for (const m of media) {
    m.media_details = asObject(m.media_details) ?? {};
    if (typeof m.media_details.file === 'string') m.media_details.file = m.media_details.file.replace(/^\/+/, '');
    m.media_details.sizes = asObject(m.media_details.sizes) ?? {};
    if (m.source_url === undefined && typeof m.url === 'string') m.source_url = m.url;
  }

  for (const [kind, items] of Object.entries(posts)) files[`posts/${kind}.json`] = items.sort((a, b) => a.id - b.id);
  for (const [tax, map] of Object.entries(terms)) files[`terms/${tax}.json`] = [...map.values()].sort((a, b) => a.id - b.id);
  files['media.json'] = media.sort((a, b) => a.id - b.id);
  files['authors.json'] = list(source, 'users').filter((u) => isObject(u) && positiveId(u.id)).map((u) => ({ id: u.id, name: String(u.name ?? ''), slug: String(u.slug ?? '') }));
  files['types.json'] = types;
  files['taxonomies.json'] = taxonomies;
  files['settings.json'] = asObject(source.settings) ?? {};
  files['menus.json'] = asObject(source.menus) ?? { menus: [], items: [], locations: {} };
  files['db/postmeta.json'] = postmeta;
  return { files, counts: { posts: Object.values(posts).reduce((n, a) => n + a.length, 0), media: media.length, terms: Object.values(terms).reduce((n, m) => n + m.size, 0), types: Object.keys(posts) } };
}

/// Writes the seed files into `dir` (a fresh temporary folder).
export async function writeSeedFiles(dir, files) {
  for (const [name, value] of Object.entries(files)) {
    const file = path.join(dir, name);
    await fs.promises.mkdir(path.dirname(file), { recursive: true });
    await fs.promises.writeFile(file, JSON.stringify(value));
  }
}
