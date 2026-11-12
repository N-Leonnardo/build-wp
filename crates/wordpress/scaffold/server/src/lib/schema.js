// content/schema.json (written by Build WP from the original site): the post types, taxonomies,
// page templates and fields the admin portal edits, and the site's settings as imported.
import fs from 'node:fs';
import path from 'node:path';
import { config } from '../config.js';
import { Setting } from '../models/index.js';

const EMPTY = {
  version: 1,
  site: { title: '', tagline: '', permalinkStructure: '/%postname%/', showOnFront: 'posts', postsPerPage: 10, categoryBase: 'category', tagBase: 'tag' },
  types: [
    { slug: 'post', label: 'Posts', singular: 'Post', hierarchical: false, hasArchive: true, archivePath: '/', pathPrefix: '/', taxonomies: ['category', 'post_tag'], supports: ['title', 'editor', 'excerpt', 'thumbnail', 'comments'], fields: [] },
    { slug: 'page', label: 'Pages', singular: 'Page', hierarchical: true, hasArchive: false, archivePath: '', pathPrefix: '/', taxonomies: [], supports: ['title', 'editor', 'thumbnail', 'page-attributes', 'templates'], fields: [] },
  ],
  taxonomies: [
    { slug: 'category', label: 'Categories', singular: 'Category', hierarchical: true, types: ['post'], pathPrefix: '/category/' },
    { slug: 'post_tag', label: 'Tags', singular: 'Tag', hierarchical: false, types: ['post'], pathPrefix: '/tag/' },
  ],
  pageTemplates: { default: { label: 'Default template', fields: [] } },
  templates: {},
  forms: [],
  roles: ['admin', 'editor', 'author', 'member'],
  features: { comments: true, members: false, catalog: false, forms: false, builders: [], plugins: [] },
};

let cached = null;

export function schema() {
  if (cached) return cached;
  const file = path.join(config.contentDir, 'schema.json');
  try {
    const loaded = JSON.parse(fs.readFileSync(file, 'utf8'));
    cached = { ...EMPTY, ...loaded, site: { ...EMPTY.site, ...(loaded.site ?? {}) }, features: { ...EMPTY.features, ...(loaded.features ?? {}) } };
  } catch {
    cached = EMPTY;
  }
  return cached;
}

/// For tests: forget the cached schema (or use this one).
export function setSchema(next) {
  cached = next ?? null;
}

export const typeOf = (slug) => schema().types.find((t) => t.slug === slug);
export const taxonomyOf = (slug) => schema().taxonomies.find((t) => t.slug === slug);

/// The site settings: what was imported, overridden by what the admin portal saved.
export async function settings() {
  const s = schema().site;
  const saved = await Setting.find().lean();
  const out = {
    title: s.title,
    tagline: s.tagline,
    permalinkStructure: s.permalinkStructure ?? '/%postname%/',
    showOnFront: s.showOnFront ?? 'posts',
    pageOnFront: s.pageOnFront ?? null,
    pageForPosts: s.pageForPosts ?? null,
    postsPerPage: Number(s.postsPerPage ?? 10) || 10,
    categoryBase: s.categoryBase || 'category',
    tagBase: s.tagBase || 'tag',
    logo: s.logo ?? null,
    icon: s.icon ?? null,
    usersCanRegister: Boolean(schema().features.members),
    commentModeration: true,
  };
  for (const { key, value } of saved) out[key] = value;
  return out;
}

export async function saveSettings(changes) {
  for (const [key, value] of Object.entries(changes)) {
    await Setting.updateOne({ key }, { $set: { value } }, { upsert: true });
  }
}
