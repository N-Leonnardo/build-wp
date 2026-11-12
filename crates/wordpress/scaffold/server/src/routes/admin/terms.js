// Taxonomy terms: categories, tags and the site's own taxonomies. Editors and admins only.
import { Router } from 'express';
import { z } from 'zod';
import { requireRole } from '../../middleware/auth.js';
import { HttpError } from '../../middleware/errors.js';
import { Content, Term } from '../../models/index.js';
import { slugify } from '../../lib/html.js';
import { normalisePath } from '../../lib/permalinks.js';
import { settings, taxonomyOf } from '../../lib/schema.js';

const router = Router();
const objectId = z.string().regex(/^[a-f0-9]{24}$/);

router.get('/', async (req, res) => {
  const taxonomy = z.string().max(60).parse(req.query.taxonomy);
  const terms = await Term.find({ taxonomy }).sort({ name: 1 }).lean();
  const counts = await Content.aggregate([{ $match: { terms: { $in: terms.map((t) => t._id) }, status: { $ne: 'trash' } } }, { $unwind: '$terms' }, { $group: { _id: '$terms', n: { $sum: 1 } } }]);
  const byId = Object.fromEntries(counts.map((c) => [String(c._id), c.n]));
  res.json({ items: terms.map((t) => ({ ...t, count: byId[String(t._id)] ?? 0 })) });
});

const body = z.object({
  taxonomy: z.string().max(60),
  name: z.string().trim().min(1).max(200),
  slug: z.string().max(200).optional(),
  description: z.string().max(5000).optional(),
  parent: objectId.nullable().optional(),
});

async function pathFor(term) {
  const tax = taxonomyOf(term.taxonomy);
  const site = await settings();
  const base = tax?.pathPrefix && tax.pathPrefix !== '/' ? tax.pathPrefix : term.taxonomy === 'category' ? `/${site.categoryBase}/` : term.taxonomy === 'post_tag' ? `/${site.tagBase}/` : `/${term.taxonomy}/`;
  const slugs = [term.slug];
  let parent = term.parent;
  for (let i = 0; parent && i < 20 && tax?.hierarchical; i += 1) {
    const p = await Term.findById(parent, { slug: 1, parent: 1 }).lean();
    if (!p) break;
    slugs.unshift(p.slug);
    parent = p.parent;
  }
  return normalisePath(`${base}/${slugs.join('/')}/`);
}

router.post('/', requireRole('editor'), async (req, res) => {
  const input = body.parse(req.body);
  if (!taxonomyOf(input.taxonomy)) throw new HttpError(400, `There's no taxonomy "${input.taxonomy}".`);
  const term = new Term({ taxonomy: input.taxonomy, name: input.name, slug: slugify(input.slug || input.name), description: input.description ?? '', parent: input.parent ?? null });
  term.path = await pathFor(term);
  await term.save();
  res.status(201).json(term);
});

router.put('/:id', requireRole('editor'), async (req, res) => {
  const term = await Term.findById(objectId.parse(req.params.id));
  if (!term) throw new HttpError(404, 'Not found');
  const input = body.partial().parse(req.body);
  if (input.name !== undefined) term.name = input.name;
  if (input.description !== undefined) term.description = input.description;
  if (input.parent !== undefined) {
    if (input.parent && String(input.parent) === String(term._id)) throw new HttpError(400, "A term can't be its own parent.");
    term.parent = input.parent ?? null;
  }
  if (input.slug !== undefined && slugify(input.slug) !== term.slug) term.slug = slugify(input.slug);
  if (term.isModified('slug') || term.isModified('parent')) term.path = await pathFor(term);
  await term.save();
  res.json(term);
});

router.delete('/:id', requireRole('editor'), async (req, res) => {
  const term = await Term.findById(objectId.parse(req.params.id));
  if (!term) throw new HttpError(404, 'Not found');
  await Content.updateMany({ terms: term._id }, { $pull: { terms: term._id } });
  await Term.updateMany({ parent: term._id }, { $set: { parent: term.parent ?? null } });
  await term.deleteOne();
  res.json({ deleted: true });
});

export default router;
