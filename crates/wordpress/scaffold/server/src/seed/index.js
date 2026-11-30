// Loads the content Build WP exported from WordPress (content/*.json) into MongoDB. Safe to run
// again: items are matched by their WordPress id, and what was edited since is kept unless
// `update` is asked for. Media files are copied into the uploads folder when they aren't there.
import fs from 'node:fs';
import path from 'node:path';
import { config } from '../config.js';
import { Comment, Content, Form, Media, Menu, Setting, Term } from '../models/index.js';
import { cleanHtml, decodeEntities, slugify, stripTags } from '../lib/html.js';
import { normalisePath } from '../lib/permalinks.js';
import { templateKey } from '../lib/resolve.js';
import { schema, setSchema } from '../lib/schema.js';

function read(dir, name, fallback = null) {
  try {
    return JSON.parse(fs.readFileSync(path.join(dir, name), 'utf8'));
  } catch {
    return fallback;
  }
}

const text = (v) => decodeEntities(typeof v === 'object' && v !== null ? (v.raw ?? v.rendered ?? '') : (v ?? ''));
const html = (v) => (typeof v === 'object' && v !== null ? (v.rendered ?? v.raw ?? '') : (v ?? ''));
const asPath = (link) => (typeof link === 'string' && link ? normalisePath(link.startsWith('http') ? new URL(link).pathname : link) : null);

/// A WordPress post status as ours.
function status(s) {
  return ['publish', 'draft', 'pending', 'private', 'future', 'trash'].includes(s) ? s : 'draft';
}

/// Values from PHP-serialised strings aren't decoded; plain strings and JSON stay as they are.
function metaValue(v) {
  if (typeof v !== 'string') return v;
  const t = v.trim();
  if ((t.startsWith('{') && t.endsWith('}')) || (t.startsWith('[') && t.endsWith(']'))) {
    try {
      return JSON.parse(t);
    } catch {
      return v;
    }
  }
  return v;
}

async function copyUploads(report) {
  const from = path.resolve(config.seedUploadsDir);
  const to = path.resolve(config.uploadsDir);
  if (from === to || !fs.existsSync(from)) return;
  const walk = async (dir) => {
    for (const entry of await fs.promises.readdir(dir, { withFileTypes: true })) {
      const src = path.join(dir, entry.name);
      if (entry.isDirectory()) await walk(src);
      else if (entry.isFile()) {
        const dest = path.join(to, path.relative(from, src));
        if (!fs.existsSync(dest)) {
          await fs.promises.mkdir(path.dirname(dest), { recursive: true });
          await fs.promises.copyFile(src, dest);
          report.counts.uploadsCopied = (report.counts.uploadsCopied ?? 0) + 1;
        }
      }
    }
  };
  await walk(from);
}

async function upsert(Model, filter, doc, update) {
  const op = update ? { $set: doc } : { $setOnInsert: doc };
  // An item that brings its own creation date keeps it (Mongoose would set its own otherwise).
  await Model.updateOne(filter, op, { upsert: true, timestamps: !('createdAt' in doc) });
  return Model.findOne(filter);
}

export async function seed({ onlyIfEmpty = false, update = false, dir = config.contentDir } = {}) {
  if (!fs.existsSync(path.join(dir, 'types.json'))) {
    console.warn(`[seed] no exported content in ${dir}`);
    return null;
  }
  if (onlyIfEmpty && (await Content.estimatedDocumentCount()) > 0) return null;
  setSchema(null);
  const sc = schema();
  const report = { counts: {} };
  const count = (k, n = 1) => (report.counts[k] = (report.counts[k] ?? 0) + n);

  await copyUploads(report);

  // Settings worth keeping as saved values (the rest come from schema.json).
  const settings = read(dir, 'settings.json', {});
  const options = read(dir, 'db/options.json', {});
  const pick = { usersCanRegister: Boolean(sc.features?.members), commentModeration: (settings.comment_moderation ?? options.comment_moderation) !== '0' };
  for (const [key, value] of Object.entries(pick)) await Setting.updateOne({ key }, { $setOnInsert: { value } }, { upsert: true });

  // Media.
  const mediaByWp = new Map();
  for (const m of read(dir, 'media.json', [])) {
    const url = asPath(m.source_url);
    if (!url) continue;
    const sizes = {};
    for (const [name, s] of Object.entries(m.media_details?.sizes ?? {})) sizes[name] = { url: asPath(s.source_url), width: s.width, height: s.height };
    const doc = await upsert(Media, { wpId: m.id }, { wpId: m.id, url, filename: path.basename(url), mimeType: m.mime_type ?? '', width: m.media_details?.width, height: m.media_details?.height, alt: m.alt_text ?? '', title: text(m.title), caption: stripTags(html(m.caption)), sizes, size: m.media_details?.filesize ?? 0 }, update);
    mediaByWp.set(m.id, doc._id);
    count('media');
  }

  // Terms (parents in a second pass).
  const termByWp = new Map();
  for (const tax of sc.taxonomies) {
    const terms = read(dir, `terms/${tax.slug}.json`, []);
    for (const t of terms) {
      const doc = await upsert(Term, { taxonomy: tax.slug, wpId: t.id }, { taxonomy: tax.slug, wpId: t.id, name: decodeEntities(t.name), slug: t.slug || slugify(t.name), description: t.description ?? '', path: asPath(t.link), fields: t.acf && typeof t.acf === 'object' ? t.acf : {} }, update);
      termByWp.set(`${tax.slug}:${t.id}`, doc._id);
      count('terms');
    }
    for (const t of terms) {
      if (t.parent) await Term.updateOne({ taxonomy: tax.slug, wpId: t.id, parent: null }, { $set: { parent: termByWp.get(`${tax.slug}:${t.parent}`) ?? null } });
    }
  }

  // Content of every type.
  const authors = new Map(read(dir, 'authors.json', []).map((a) => [a.id, a]));
  const postmeta = read(dir, 'db/postmeta.json', {});
  const storeProducts = new Map(read(dir, 'store-products.json', []).map((p) => [p.id, p]));
  const taxBase = Object.fromEntries(Object.entries(read(dir, 'taxonomies.json', {}) ?? {}).map(([slug, t]) => [slug, t?.rest_base ?? slug]));
  const contentByWp = new Map();
  const frontId = Number(sc.site.pageOnFront) || null;
  for (const type of sc.types) {
    const items = read(dir, `posts/${type.slug}.json`, []);
    for (const item of items) {
      const meta = postmeta[String(item.id)] ?? {};
      const fields = {};
      for (const source of [item.meta, meta, item.acf, item.fields]) {
        if (!source || typeof source !== 'object' || Array.isArray(source)) continue;
        for (const [k, v] of Object.entries(source)) if (!k.startsWith('_') && v !== null && v !== '') fields[k] = metaValue(v);
      }
      if (type.slug === 'product') {
        const sp = storeProducts.get(item.id);
        const minor = Number(sp?.prices?.currency_minor_unit ?? 2);
        const money = (v) => (v === undefined || v === null || v === '' ? undefined : Number(v) / 10 ** minor);
        Object.assign(fields, {
          price: money(sp?.prices?.price) ?? (meta._price ? Number(meta._price) : undefined),
          regular_price: money(sp?.prices?.regular_price) ?? (meta._regular_price ? Number(meta._regular_price) : undefined),
          sale_price: money(sp?.prices?.sale_price) ?? (meta._sale_price ? Number(meta._sale_price) : undefined),
          currency: sp?.prices?.currency_code,
          currency_symbol: sp?.prices?.currency_symbol,
          price_html: sp?.price_html,
          sku: sp?.sku ?? meta._sku,
          stock_status: sp?.is_in_stock === false ? 'outofstock' : (meta._stock_status ?? 'instock'),
          gallery: (sp?.images ?? []).map((i) => mediaByWp.get(i.id) ?? null).filter(Boolean).map(String),
          attributes: sp?.attributes ?? [],
        });
        for (const k of Object.keys(fields)) if (fields[k] === undefined) delete fields[k];
      }
      const terms = [];
      for (const tax of type.taxonomies ?? []) {
        for (const id of item[taxBase[tax] ?? tax] ?? []) {
          const t = termByWp.get(`${tax}:${id}`);
          if (t) terms.push(t);
        }
      }
      const author = authors.get(item.author);
      const isFront = type.slug === 'page' && frontId && item.id === frontId;
      const imported = meta.build_wp_import ?? item.meta?.build_wp_import ?? {};
      const canonicalTitle = text(item.post_title ?? item.postTitle ?? imported.post_title ?? item.title);
      const titleMap = item.titleMap ?? item.title_map ?? imported.title_map ?? {};
      // Reserved metadata is not an editable ACF field. Retain the namespace too for older
      // normalized exports, but keep a separate provenance record safe from editor round-trips.
      const doc = {
        wpId: item.id,
        type: type.slug,
        title: canonicalTitle,
        postTitle: canonicalTitle,
        titleMap,
        importMeta: { ...imported, post_title: canonicalTitle, title_map: titleMap, acf_raw: item.acf_raw ?? imported.acf_raw ?? null, terms: item.terms ?? imported.terms ?? null },
        slug: item.slug || slugify(canonicalTitle),
        status: status(item.status),
        content: cleanHtml(html(item.content)),
        excerpt: cleanHtml(html(item.excerpt)),
        path: isFront ? '/' : asPath(item.link),
        menuOrder: item.menu_order ?? 0,
        template: templateKey(item.template || meta._wp_page_template || '').replace(/^default$/, ''),
        fields,
        featuredMedia: mediaByWp.get(item.featured_media) ?? null,
        terms,
        authorName: author?.name ?? '',
        authorSlug: author?.slug ?? '',
        commentStatus: item.comment_status === 'open' ? 'open' : 'closed',
        publishedAt: item.date_gmt ? new Date(`${item.date_gmt}Z`) : item.date ? new Date(item.date) : null,
        seo: item.yoast_head_json ? { title: item.yoast_head_json.title, description: item.yoast_head_json.description } : {},
        builder: meta._elementor_edit_mode === 'builder' || meta._elementor_data ? 'elementor' : meta._et_pb_use_builder === 'on' ? 'divi' : '',
      };
      const saved = await upsert(Content, { type: type.slug, wpId: item.id }, doc, update);
      contentByWp.set(item.id, saved._id);
      count(`content:${type.slug}`);
    }
    for (const item of items) {
      if (item.parent) await Content.updateOne({ type: type.slug, wpId: item.id, parent: null }, { $set: { parent: contentByWp.get(item.parent) ?? null } });
    }
  }

  // Menus: from the REST export (WordPress 5.9+), else the database fallback.
  const menus = read(dir, 'menus.json', null);
  const dbMenus = read(dir, 'db/menus.json', null);
  const locations = menus?.locations && typeof menus.locations === 'object' ? menus.locations : {};
  const locationsOf = (menuId) => Object.entries(locations).filter(([, l]) => Number(l?.menu) === Number(menuId)).map(([name]) => name);
  if (menus?.menus?.length) {
    for (const m of menus.menus) {
      const items = (menus.items ?? [])
        .filter((i) => [].concat(i.menus ?? []).map(Number).includes(Number(m.id)))
        .map((i) => ({ wpId: i.id, title: text(i.title), url: i.url ? (i.url.startsWith('http') ? i.url : normalisePath(i.url)) : '/', target: i.target ?? '', classes: i.classes ?? [], parent: i.parent ?? 0, order: i.menu_order ?? 0, objectType: i.object ?? '', objectId: i.object_id ?? 0 }))
        .sort((a, b) => a.order - b.order);
      await upsert(Menu, { wpId: m.id }, { wpId: m.id, name: decodeEntities(m.name), slug: m.slug ?? slugify(m.name), locations: m.locations?.length ? m.locations : locationsOf(m.id), items }, update);
      count('menus');
    }
  } else if (dbMenus?.menus?.length) {
    for (const m of dbMenus.menus) {
      const items = (dbMenus.items ?? [])
        .filter((i) => String(i.menu) === String(m.id))
        .map((i) => {
          const meta = postmeta[String(i.id)] ?? {};
          const objectId = Number(meta._menu_item_object_id ?? 0);
          const linked = meta._menu_item_type === 'post_type' ? contentByWp.get(objectId) : null;
          return { wpId: Number(i.id), title: decodeEntities(i.title), url: meta._menu_item_url || '', target: meta._menu_item_target ?? '', parent: Number(meta._menu_item_menu_item_parent ?? 0), order: Number(i.menu_order ?? 0), objectType: meta._menu_item_object ?? '', objectId, linked };
        })
        .sort((a, b) => a.order - b.order);
      for (const it of items) {
        if (!it.url && it.linked) it.url = (await Content.findById(it.linked, { path: 1 }).lean())?.path ?? '/';
        if (!it.title && it.linked) it.title = (await Content.findById(it.linked, { title: 1 }).lean())?.title ?? '';
        delete it.linked;
      }
      await upsert(Menu, { wpId: Number(m.id) }, { wpId: Number(m.id), name: decodeEntities(m.name), slug: m.slug, locations: [], items }, update);
      count('menus');
    }
  }

  // Comments (public ones; parents in a second pass).
  const comments = read(dir, 'comments.json', []);
  const commentByWp = new Map();
  for (const c of comments) {
    const post = contentByWp.get(c.post);
    if (!post) continue;
    const created = c.date_gmt ? { createdAt: new Date(`${c.date_gmt}Z`), updatedAt: new Date(`${c.date_gmt}Z`) } : {};
    const doc = await upsert(Comment, { wpId: c.id }, { wpId: c.id, post, authorName: decodeEntities(c.author_name || 'Anonymous'), authorUrl: c.author_url ?? '', content: cleanHtml(html(c.content)), status: c.status === 'approved' || c.status === 'approve' ? 'approved' : 'pending', ...created }, update);
    commentByWp.set(c.id, doc._id);
    count('comments');
  }
  for (const c of comments) {
    if (c.parent && commentByWp.get(c.parent)) await Comment.updateOne({ wpId: c.id }, { $set: { parent: commentByWp.get(c.parent) } });
  }

  // Forms.
  for (const f of read(dir, 'forms.json', [])) {
    const key = String(f.slug || f.id);
    await upsert(Form, { key }, { wpId: Number(f.id) || undefined, key, title: text(f.title) || key, plugin: f.plugin ?? '', fields: (f.fields ?? []).map((x) => ({ name: x.name, type: x.type ?? 'text', label: x.label ?? x.name, required: Boolean(x.required), options: x.options ?? [] })) }, update);
    count('forms');
  }
  return report;
}
