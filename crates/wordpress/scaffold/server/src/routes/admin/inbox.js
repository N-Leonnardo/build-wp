// The inbox: form submissions (read, delete, export as CSV) and comments (approve, hold, spam,
// delete). Editors and admins.
import { Router } from 'express';
import { z } from 'zod';
import { requireRole } from '../../middleware/auth.js';
import { HttpError } from '../../middleware/errors.js';
import { Comment, Content, Form, Submission } from '../../models/index.js';

const router = Router();
const objectId = z.string().regex(/^[a-f0-9]{24}$/);
router.use(['/forms', '/submissions', '/comments'], requireRole('editor'));

router.get('/forms', async (_req, res) => {
  const forms = await Form.find({}, { key: 1, title: 1, plugin: 1, fields: 1 }).sort({ title: 1 }).lean();
  const unread = await Submission.aggregate([{ $match: { read: false } }, { $group: { _id: '$form', n: { $sum: 1 } } }]);
  const byForm = Object.fromEntries(unread.map((u) => [String(u._id), u.n]));
  res.json({ items: forms.map((f) => ({ ...f, unread: byForm[String(f._id)] ?? 0 })) });
});

const page = z.object({ form: objectId.optional(), page: z.coerce.number().int().min(1).default(1), perPage: z.coerce.number().int().min(1).max(200).default(50) });

router.get('/submissions', async (req, res) => {
  const q = page.parse(req.query);
  const filter = q.form ? { form: q.form } : {};
  const [total, items] = await Promise.all([Submission.countDocuments(filter), Submission.find(filter).sort({ createdAt: -1 }).skip((q.page - 1) * q.perPage).limit(q.perPage).populate('form', 'title key').lean()]);
  res.json({ items, pagination: { page: q.page, perPage: q.perPage, total, pages: Math.max(1, Math.ceil(total / q.perPage)) } });
});

/// A CSV cell: quoted, and never read as a formula by a spreadsheet.
function cell(v) {
  let s = Array.isArray(v) ? v.join(', ') : String(v ?? '');
  if (/^[=+\-@\t\r]/.test(s)) s = `'${s}`;
  return `"${s.replace(/"/g, '""')}"`;
}

router.get('/submissions/export.csv', async (req, res) => {
  const formId = objectId.parse(req.query.form);
  const form = await Form.findById(formId).lean();
  if (!form) throw new HttpError(404, 'Not found');
  const rows = await Submission.find({ form: form._id }).sort({ createdAt: 1 }).lean();
  const names = form.fields.map((f) => f.name);
  const lines = [['date', 'page', ...names].map(cell).join(',')];
  for (const r of rows) lines.push([r.createdAt.toISOString(), r.page, ...names.map((n) => r.data?.[n])].map(cell).join(','));
  res.setHeader('Content-Type', 'text/csv; charset=utf-8');
  res.setHeader('Content-Disposition', `attachment; filename="${String(form.key).replace(/[^a-z0-9_-]/gi, '') || 'form'}-submissions.csv"`);
  res.send(`\ufeff${lines.join('\r\n')}`);
});

router.get('/submissions/:id', async (req, res) => {
  const s = await Submission.findByIdAndUpdate(objectId.parse(req.params.id), { $set: { read: true } }, { new: true }).populate('form', 'title key fields').lean();
  if (!s) throw new HttpError(404, 'Not found');
  res.json(s);
});

router.delete('/submissions/:id', async (req, res) => {
  await Submission.deleteOne({ _id: objectId.parse(req.params.id) });
  res.json({ deleted: true });
});

router.get('/comments', async (req, res) => {
  const q = z.object({ status: z.enum(['approved', 'pending', 'spam', 'trash', 'all']).default('pending'), page: z.coerce.number().int().min(1).default(1), perPage: z.coerce.number().int().min(1).max(200).default(50) }).parse(req.query);
  const filter = q.status === 'all' ? { status: { $ne: 'trash' } } : { status: q.status };
  const [total, items] = await Promise.all([Comment.countDocuments(filter), Comment.find(filter).sort({ createdAt: -1 }).skip((q.page - 1) * q.perPage).limit(q.perPage).populate({ path: 'post', select: 'title path', model: Content }).lean()]);
  res.json({ items, pagination: { page: q.page, perPage: q.perPage, total, pages: Math.max(1, Math.ceil(total / q.perPage)) } });
});

router.put('/comments/:id', async (req, res) => {
  const { status } = z.object({ status: z.enum(['approved', 'pending', 'spam', 'trash']) }).parse(req.body);
  const c = await Comment.findByIdAndUpdate(objectId.parse(req.params.id), { $set: { status } }, { new: true }).lean();
  if (!c) throw new HttpError(404, 'Not found');
  res.json(c);
});

router.delete('/comments/:id', async (req, res) => {
  const id = objectId.parse(req.params.id);
  await Comment.updateMany({ parent: id }, { $set: { parent: null } });
  await Comment.deleteOne({ _id: id });
  res.json({ deleted: true });
});

export default router;
