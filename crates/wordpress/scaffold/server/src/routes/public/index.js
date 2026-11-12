// The public API the site client uses: resolving addresses, the site's settings and menus, lists
// of content, comments, forms, and members signing up and in.
import bcrypt from 'bcryptjs';
import { Router } from 'express';
import rateLimit from 'express-rate-limit';
import { z } from 'zod';
import { endSession, requireCsrf, startSession } from '../../middleware/auth.js';
import { HttpError } from '../../middleware/errors.js';
import { Comment, Content, Form, Menu, Submission, Term, User } from '../../models/index.js';
import { textToHtml } from '../../lib/html.js';
import { mailEnabled, sendMail } from '../../lib/mail.js';
import { present, resolve } from '../../lib/resolve.js';
import { schema, settings } from '../../lib/schema.js';

const router = Router();
const testing = process.env.NODE_ENV === 'test';
const limiter = (max, minutes = 15) => rateLimit({ windowMs: minutes * 60 * 1000, limit: testing ? 10_000 : max, standardHeaders: 'draft-7', legacyHeaders: false });

router.use(requireCsrf);

router.get('/resolve', async (req, res) => {
  const { _path: path = '/', ...rest } = req.query;
  const result = await resolve(String(path), rest, req.user);
  res.status(result.status).json(result);
});

router.get('/site', async (_req, res) => {
  const s = await settings();
  const sc = schema();
  res.json({
    title: s.title,
    tagline: s.tagline,
    logo: s.logo,
    icon: s.icon,
    postsPerPage: s.postsPerPage,
    usersCanRegister: Boolean(s.usersCanRegister),
    features: sc.features,
    types: sc.types.map((t) => ({ slug: t.slug, label: t.label, singular: t.singular, archivePath: t.archivePath })),
    taxonomies: sc.taxonomies.map((t) => ({ slug: t.slug, label: t.label })),
  });
});

router.get('/menus', async (_req, res) => {
  const menus = await Menu.find({}, { name: 1, slug: 1, locations: 1, items: 1 }).lean();
  const locations = {};
  for (const m of menus) for (const l of m.locations ?? []) locations[l] = m.slug || String(m._id);
  res.json({ locations, menus: menus.map((m) => ({ id: String(m._id), name: m.name, slug: m.slug, locations: m.locations, items: m.items })) });
});

const listQuery = z.object({
  type: z.string().max(60).default('post'),
  page: z.coerce.number().int().min(1).max(10_000).default(1),
  perPage: z.coerce.number().int().min(1).max(100).default(10),
  taxonomy: z.string().max(60).optional(),
  term: z.string().max(200).optional(),
  search: z.string().max(200).optional(),
  orderby: z.enum(['date', 'title', 'menu_order']).default('date'),
  order: z.enum(['asc', 'desc']).default('desc'),
  exclude: z.string().max(30).optional(),
});

router.get('/content', async (req, res) => {
  const q = listQuery.parse(req.query);
  const filter = { type: q.type, status: 'publish', visibility: 'public' };
  if (q.taxonomy && q.term) {
    const term = await Term.findOne({ taxonomy: q.taxonomy, slug: q.term }, { _id: 1 }).lean();
    filter.terms = term ? term._id : null;
  }
  if (q.search) filter.$text = { $search: q.search };
  if (q.exclude && /^[a-f0-9]{24}$/.test(q.exclude)) filter._id = { $ne: q.exclude };
  const dir = q.order === 'asc' ? 1 : -1;
  const sort = q.orderby === 'title' ? { title: dir } : q.orderby === 'menu_order' ? { menuOrder: dir, title: 1 } : { publishedAt: dir, _id: dir };
  const [total, docs] = await Promise.all([Content.countDocuments(filter), Content.find(filter).sort(sort).skip((q.page - 1) * q.perPage).limit(q.perPage).lean()]);
  res.json({ items: await Promise.all(docs.map((d) => present(d))), pagination: { page: q.page, perPage: q.perPage, total, pages: Math.max(1, Math.ceil(total / q.perPage)) } });
});

router.get('/content/:id/comments', async (req, res) => {
  if (!/^[a-f0-9]{24}$/.test(req.params.id)) throw new HttpError(404, 'Not found');
  const comments = await Comment.find({ post: req.params.id, status: 'approved' }, { authorName: 1, authorUrl: 1, content: 1, parent: 1, createdAt: 1 }).sort({ createdAt: 1 }).lean();
  res.json({ comments });
});

const commentBody = z.object({
  post: z.string().regex(/^[a-f0-9]{24}$/),
  parent: z.string().regex(/^[a-f0-9]{24}$/).optional().nullable(),
  authorName: z.string().trim().min(1).max(100).optional(),
  authorEmail: z.string().trim().email().max(200).optional(),
  authorUrl: z.string().trim().url().max(300).optional().or(z.literal('')),
  content: z.string().trim().min(2).max(5000),
  website: z.string().max(0).optional(),
});

router.post('/comments', limiter(10), async (req, res) => {
  const body = commentBody.parse(req.body);
  const post = await Content.findOne({ _id: body.post, status: 'publish' }, { commentStatus: 1 }).lean();
  if (!post || post.commentStatus !== 'open') throw new HttpError(403, 'Comments are closed.');
  const signedIn = req.user;
  if (!signedIn && (!body.authorName || !body.authorEmail)) throw new HttpError(400, 'Your name and email are needed.');
  const s = await settings();
  const trusted = signedIn && ['admin', 'editor'].includes(signedIn.role);
  const comment = await Comment.create({
    post: post._id,
    parent: body.parent ?? null,
    authorName: signedIn?.name ?? body.authorName,
    authorEmail: signedIn?.email ?? body.authorEmail,
    authorUrl: body.authorUrl || '',
    user: signedIn?._id ?? null,
    content: textToHtml(body.content),
    status: trusted || s.commentModeration === false ? 'approved' : 'pending',
  });
  res.status(201).json({ id: String(comment._id), status: comment.status });
});

async function findForm(key) {
  const asNumber = Number(key);
  return Form.findOne(Number.isFinite(asNumber) && String(asNumber) === key ? { $or: [{ wpId: asNumber }, { key }] } : { key }).lean();
}

router.get('/forms/:key', async (req, res) => {
  const form = await findForm(String(req.params.key));
  if (!form) throw new HttpError(404, 'Not found');
  res.json({ key: form.key, title: form.title, fields: form.fields, successMessage: form.successMessage });
});

/// Check a submission against the form's fields; returns the cleaned values or the problems.
export function validateSubmission(fields, input) {
  const values = {};
  const errors = {};
  for (const f of fields) {
    if (f.type === 'file') continue;
    let v = input?.[f.name];
    if (Array.isArray(v)) v = v.map((x) => String(x).slice(0, 500)).slice(0, 50);
    else if (v !== undefined && v !== null) v = String(v).slice(0, f.type === 'textarea' ? 10_000 : 1000).trim();
    const empty = v === undefined || v === null || v === '' || (Array.isArray(v) && v.length === 0);
    if (f.type === 'acceptance') {
      if (f.required && !(v === 'true' || v === 'on' || v === '1' || v === 'yes')) errors[f.name] = 'Please accept to continue.';
      continue;
    }
    if (empty) {
      if (f.required) errors[f.name] = 'This field is required.';
      continue;
    }
    if (f.type === 'email' && !z.string().email().safeParse(v).success) errors[f.name] = 'Enter a valid email address.';
    if (f.type === 'url' && !z.string().url().safeParse(v).success) errors[f.name] = 'Enter a valid address.';
    if (f.type === 'number' && !Number.isFinite(Number(v))) errors[f.name] = 'Enter a number.';
    const options = f.options ?? [];
    if (['select', 'radio'].includes(f.type) && options.length && !options.includes(v)) errors[f.name] = 'Choose one of the options.';
    if (f.type === 'checkbox' && options.length && ![].concat(v).every((x) => options.includes(x))) errors[f.name] = 'Choose from the options.';
    values[f.name] = v;
  }
  return { values, errors };
}

router.post('/forms/:key/submit', limiter(20), async (req, res) => {
  const form = await findForm(String(req.params.key));
  if (!form) throw new HttpError(404, 'Not found');
  // A filled honeypot is a bot: answer as if it worked.
  if (req.body?._bwp_hp) return res.json({ ok: true, message: form.successMessage });
  const { values, errors } = validateSubmission(form.fields, req.body?.data ?? req.body);
  if (Object.keys(errors).length) return res.status(422).json({ error: 'Please check the highlighted fields.', fields: errors });
  await Submission.create({ form: form._id, data: values, page: String(req.body?.page ?? '').slice(0, 500) });
  if (mailEnabled()) {
    const text = Object.entries(values).map(([k, v]) => `${k}: ${[].concat(v).join(', ')}`).join('\n');
    const replyTo = form.fields.find((f) => f.type === 'email' && values[f.name])?.name;
    sendMail({ subject: `New submission: ${form.title}`, text, replyTo: replyTo ? values[replyTo] : undefined }).catch((e) => console.error('[mail]', e.message));
  }
  res.json({ ok: true, message: form.successMessage });
});

// Accounts: members (and staff) signing in; members signing up when the site allows it.
const credentials = z.object({ email: z.string().trim().toLowerCase().email().max(200), password: z.string().min(1).max(200) });
// Compared against when the email is unknown, so the answer takes as long either way.
const DUMMY_HASH = bcrypt.hashSync('build-wp-no-such-user', 12);

router.post('/auth/login', limiter(10), async (req, res) => {
  const { email, password } = credentials.parse(req.body);
  const user = await User.findOne({ email });
  const ok = await bcrypt.compare(password, user?.passwordHash ?? DUMMY_HASH);
  if (!user || !ok || user.status !== 'active') throw new HttpError(401, 'The email or password is wrong.');
  user.lastLoginAt = new Date();
  await user.save();
  const csrfToken = startSession(res, user);
  res.json({ user: { id: String(user._id), name: user.name, email: user.email, role: user.role }, csrfToken });
});

router.post('/auth/logout', async (req, res) => {
  if (req.user) await User.updateOne({ _id: req.user._id }, { $inc: { tokenVersion: 1 } });
  endSession(res);
  res.json({ ok: true });
});

router.get('/auth/me', (req, res) => {
  res.json({ user: req.user ? { id: req.user.id, name: req.user.name, email: req.user.email, role: req.user.role } : null, csrfToken: req.cookies?.bwp_csrf ?? null });
});

const signup = z.object({ name: z.string().trim().min(1).max(100), email: z.string().trim().toLowerCase().email().max(200), password: z.string().min(10).max(200) });

router.post('/auth/register', limiter(5, 60), async (req, res) => {
  const s = await settings();
  if (!s.usersCanRegister) throw new HttpError(403, "This site doesn't take new members.");
  const body = signup.parse(req.body);
  if (await User.exists({ email: body.email })) throw new HttpError(409, 'An account with this email already exists. Sign in instead.');
  const user = await User.create({ name: body.name, email: body.email, passwordHash: await bcrypt.hash(body.password, 12), role: 'member' });
  const csrfToken = startSession(res, user);
  res.status(201).json({ user: { id: String(user._id), name: user.name, email: user.email, role: user.role }, csrfToken });
});

export default router;
