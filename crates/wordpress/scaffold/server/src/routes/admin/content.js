// Content of every type: list, read, create, update, trash and delete. Authors edit only their
// own items and no pages; editors and admins edit everything.
import { Router } from 'express';
import mongoose from 'mongoose';
import { z } from 'zod';
import { atLeast } from '../../middleware/auth.js';
import { HttpError } from '../../middleware/errors.js';
import { Content, Media, Term } from '../../models/index.js';
import { cleanHtml, slugify } from '../../lib/html.js';
import { computePath, uniqueSlug } from '../../lib/permalinks.js';
import { schema, settings, typeOf } from '../../lib/schema.js';

const router = Router();
const objectId = z.string().regex(/^[a-f0-9]{24}$/);

function canEdit(user, doc) {
  if (atLeast(user, 'editor')) return true;
  return doc.type !== 'page' && String(doc.author ?? '') === user.id;
}

/// Sanitise rich-text values in custom fields (by the field definitions), and cap the rest.
function cleanFields(fields, definitions) {
  if (!fields || typeof fields !== 'object' || Array.isArray(fields)) return {};
  const byName = Object.fromEntries((definitions ?? []).map((d) => [d.name, d]));
  const out = {};
  for (const [k, v] of Object.entries(fields)) {
    const def = byName[k];
    if (def?.type === 'richtext' && typeof v === 'string') out[k] = cleanHtml(v);
    else if (def?.type === 'repeater' && Array.isArray(v)) out[k] = v.slice(0, 500).map((row) => cleanFields(row, def.fields));
    else if (def?.type === 'group' && v && typeof v === 'object') out[k] = cleanFields(v, def.fields);
    else out[k] = v;
  }
  if (JSON.stringify(out).length > 2_000_000) throw new HttpError(413, 'The custom fields are too large.');
  return out;
}

function fieldDefinitions(doc) {
  const type = typeOf(doc.type);
  const tpl = doc.template ? schema().pageTemplates?.[doc.template] : null;
  return [...(type?.fields ?? []), ...(tpl?.fields ?? [])];
}

const listQuery = z.object({
  type: z.string().max(60),
  status: z.enum(['any', 'publish', 'draft', 'pending', 'private', 'future', 'trash']).default('any'),
  search: z.string().max(200).optional(),
  page: z.coerce.number().int().min(1).default(1),
  perPage: z.coerce.number().int().min(1).max(200).default(20),
});

router.get('/', async (req, res) => {
  const q = listQuery.parse(req.query);
  const filter = { type: q.type };
  filter.status = q.status === 'any' ? { $ne: 'trash' } : q.status;
  if (q.search) filter.title = { $regex: q.search.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), $options: 'i' };
  if (!atLeast(req.user, 'editor')) filter.author = req.user._id;
  const [total, items] = await Promise.all([
    Content.countDocuments(filter),
    Content.find(filter, { wpId: 1, title: 1, slug: 1, status: 1, path: 1, updatedAt: 1, publishedAt: 1, authorName: 1, template: 1, parent: 1, menuOrder: 1 })
      .sort(typeOf(q.type)?.hierarchical ? { menuOrder: 1, title: 1 } : { publishedAt: -1, updatedAt: -1 })
      .skip((q.page - 1) * q.perPage)
      .limit(q.perPage)
      .lean(),
  ]);
  res.json({ items, pagination: { page: q.page, perPage: q.perPage, total, pages: Math.max(1, Math.ceil(total / q.perPage)) } });
});

router.get('/:id', async (req, res) => {
  const id = objectId.parse(req.params.id);
  const doc = await Content.findById(id).lean();
  if (!doc) throw new HttpError(404, 'Not found');
  if (!canEdit(req.user, doc)) throw new HttpError(403, "You can't edit this.");
  const featured = doc.featuredMedia ? await Media.findById(doc.featuredMedia, { url: 1, alt: 1 }).lean() : null;
  res.json({ ...doc, featuredMediaItem: featured });
});

const body = z.object({
  type: z.string().max(60),
  title: z.string().max(500).default(''),
  slug: z.string().max(200).optional(),
  status: z.enum(['publish', 'draft', 'pending', 'private', 'future', 'trash']).default('draft'),
  content: z.string().max(5_000_000).optional(),
  excerpt: z.string().max(50_000).optional(),
  parent: objectId.nullable().optional(),
  menuOrder: z.coerce.number().int().optional(),
  template: z.string().max(120).optional(),
  fields: z.record(z.any()).optional(),
  featuredMedia: objectId.nullable().optional(),
  terms: z.array(objectId).max(500).optional(),
  commentStatus: z.enum(['open', 'closed']).optional(),
  visibility: z.enum(['public', 'members']).optional(),
  publishedAt: z.coerce.date().nullable().optional(),
  seo: z.object({ title: z.string().max(300).optional(), description: z.string().max(1000).optional() }).optional(),
});

async function save(doc, input, user) {
  const type = typeOf(input.type ?? doc.type);
  if (!type) throw new HttpError(400, `There's no content type "${input.type}".`);
  if (!atLeast(user, 'editor') && type.slug === 'page') throw new HttpError(403, 'Authors can\'t edit pages.');
  if (input.status === 'publish' && doc.status !== 'publish' && !atLeast(user, 'author')) throw new HttpError(403, "You can't publish.");
  const before = { slug: doc.slug, parent: String(doc.parent ?? ''), publishedAt: doc.publishedAt?.getTime?.() ?? null, status: doc.status };
  doc.type = type.slug;
  if (input.title !== undefined) doc.title = input.title;
  if (input.content !== undefined) doc.content = cleanHtml(input.content);
  if (input.excerpt !== undefined) doc.excerpt = cleanHtml(input.excerpt);
  if (input.parent !== undefined) {
    if (input.parent && String(input.parent) === String(doc._id)) throw new HttpError(400, "An item can't be its own parent.");
    doc.parent = input.parent ?? null;
  }
  if (input.menuOrder !== undefined) doc.menuOrder = input.menuOrder;
  if (input.template !== undefined) doc.template = input.template;
  if (input.featuredMedia !== undefined) doc.featuredMedia = input.featuredMedia ?? null;
  if (input.terms !== undefined) {
    const allowed = new Set(type.taxonomies ?? []);
    const found = await Term.find({ _id: { $in: input.terms } }, { taxonomy: 1 }).lean();
    doc.terms = found.filter((t) => allowed.has(t.taxonomy)).map((t) => t._id);
  }
  if (input.commentStatus !== undefined) doc.commentStatus = input.commentStatus;
  if (input.visibility !== undefined) doc.visibility = input.visibility;
  if (input.seo !== undefined) doc.seo = input.seo;
  if (input.fields !== undefined) doc.fields = cleanFields(input.fields, fieldDefinitions(doc));
  if (input.publishedAt !== undefined) doc.publishedAt = input.publishedAt;
  if (input.status !== undefined) doc.status = input.status;
  if (doc.status === 'publish' && !doc.publishedAt) doc.publishedAt = new Date();
  if (!doc.author && user) {
    doc.author = user._id;
    doc.authorName ||= user.name;
    doc.authorSlug ||= slugify(user.name);
  }
  // Imported slugs (which may hold characters slugify would change) stay unless a new one is given.
  const wanted = input.slug ? slugify(input.slug) : doc.slug || slugify(doc.title);
  doc.slug = await uniqueSlug(wanted, doc);

  // A new address when the item is new, or its slug, parent or date changed (imported items
  // keep theirs otherwise, so old links keep working).
  const changed = before.slug !== doc.slug || before.parent !== String(doc.parent ?? '') || before.publishedAt !== (doc.publishedAt?.getTime?.() ?? null);
  if (!doc.path || changed) {
    const site = await settings();
    const front = site.pageOnFront ? await Content.findOne({ type: 'page', $or: [{ wpId: Number(site.pageOnFront) || -1 }, ...(mongoose.isValidObjectId(site.pageOnFront) ? [{ _id: site.pageOnFront }] : [])] }, { _id: 1 }).lean() : null;
    const termSlugs = doc.terms?.length ? (await Term.find({ _id: { $in: doc.terms }, taxonomy: 'category' }, { slug: 1 }).lean()).map((t) => t.slug) : [];
    for (let n = 0; n < 50; n += 1) {
      const path = await computePath(doc, { permalinkStructure: site.permalinkStructure, frontPageId: front?._id, termSlugs });
      const clash = path !== '/' && (await Content.exists({ path, _id: { $ne: doc._id }, status: { $ne: 'trash' } }));
      if (!clash) {
        doc.path = path;
        break;
      }
      doc.slug = await uniqueSlug(`${wanted}-${n + 2}`, doc);
    }
  }
  await doc.save();
  return doc;
}

router.post('/', async (req, res) => {
  const input = body.parse(req.body);
  const doc = new Content({ type: input.type, author: req.user._id, authorName: req.user.name, authorSlug: slugify(req.user.name) });
  await save(doc, input, req.user);
  res.status(201).json(doc);
});

router.put('/:id', async (req, res) => {
  const id = objectId.parse(req.params.id);
  const doc = await Content.findById(id);
  if (!doc) throw new HttpError(404, 'Not found');
  if (!canEdit(req.user, doc)) throw new HttpError(403, "You can't edit this.");
  const input = body.partial().parse(req.body);
  await save(doc, { ...input, type: doc.type }, req.user);
  res.json(doc);
});

router.delete('/:id', async (req, res) => {
  const id = objectId.parse(req.params.id);
  const doc = await Content.findById(id);
  if (!doc) throw new HttpError(404, 'Not found');
  if (!canEdit(req.user, doc)) throw new HttpError(403, "You can't delete this.");
  if (req.query.force === 'true' || doc.status === 'trash') {
    await Content.updateMany({ parent: doc._id }, { $set: { parent: doc.parent ?? null } });
    await doc.deleteOne();
    return res.json({ deleted: true });
  }
  doc.status = 'trash';
  await doc.save();
  res.json({ trashed: true });
});

export default router;
