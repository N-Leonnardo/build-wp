// The admin portal's API: first-run setup, then (signed in as staff) content of every type,
// taxonomies, media, comments, form submissions, users and settings.
import bcrypt from 'bcryptjs';
import { Router } from 'express';
import { z } from 'zod';
import { atLeast, requireCsrf, requireRole, startSession } from '../../middleware/auth.js';
import { HttpError } from '../../middleware/errors.js';
import { Comment, Content, Form, Media, Setting, Submission, User } from '../../models/index.js';
import { schema, settings } from '../../lib/schema.js';
import contentRouter from './content.js';
import importRouter from './import.js';
import inboxRouter from './inbox.js';
import mediaRouter from './media.js';
import termsRouter from './terms.js';
import usersRouter from './users.js';

const router = Router();
router.use(requireCsrf);

// First run: the portal asks for the first admin account while there is none.
router.get('/setup', async (_req, res) => {
  res.json({ needed: !(await User.exists({ role: 'admin' })) });
});

const setupBody = z.object({
  name: z.string().trim().min(1).max(100),
  email: z.string().trim().toLowerCase().email().max(200),
  password: z.string().min(12, 'Use at least 12 characters.').max(200),
});

router.post('/setup', async (req, res) => {
  const body = setupBody.parse(req.body);
  if (await User.exists({ role: 'admin' })) throw new HttpError(409, 'The site already has an admin. Sign in instead.');
  // Only one setup can win, even when two arrive together.
  try {
    await Setting.create({ key: 'setup:first-admin', value: new Date().toISOString() });
  } catch {
    throw new HttpError(409, 'The site already has an admin. Sign in instead.');
  }
  const user = await User.create({ name: body.name, email: body.email, passwordHash: await bcrypt.hash(body.password, 12), role: 'admin' });
  const csrfToken = startSession(res, user);
  res.status(201).json({ user: { id: String(user._id), name: user.name, email: user.email, role: user.role }, csrfToken });
});

// Everything below is for staff.
router.use(requireRole('author'));

router.get('/schema', async (_req, res) => {
  res.json({ ...schema(), settings: await settings() });
});

router.get('/stats', async (req, res) => {
  const editor = atLeast(req.user, 'editor');
  const byType = await Content.aggregate([...(editor ? [] : [{ $match: { author: req.user._id, type: { $ne: 'page' } } }]), { $group: { _id: { type: '$type', status: '$status' }, n: { $sum: 1 } } }]);
  const counts = {};
  for (const { _id, n } of byType) {
    counts[_id.type] ??= {};
    counts[_id.type][_id.status] = n;
  }
  const [pendingComments, unreadSubmissions, users, media, forms] = await Promise.all([
    editor ? Comment.countDocuments({ status: 'pending' }) : 0,
    editor ? Submission.countDocuments({ read: false }) : 0,
    atLeast(req.user, 'admin') ? User.countDocuments() : 0,
    Media.countDocuments(),
    editor ? Form.countDocuments() : 0,
  ]);
  res.json({ content: counts, pendingComments, unreadSubmissions, users, media, forms });
});

router.use('/content', contentRouter);
router.use('/terms', termsRouter);
router.use('/media', mediaRouter);
router.use('/', inboxRouter);
router.use('/users', requireRole('admin'), usersRouter);
router.use('/import', requireRole('admin'), importRouter);

const settingsBody = z
  .object({
    title: z.string().max(200),
    tagline: z.string().max(500),
    logo: z.string().max(500).nullable(),
    icon: z.string().max(500).nullable(),
    postsPerPage: z.coerce.number().int().min(1).max(100),
    showOnFront: z.enum(['posts', 'page']),
    pageOnFront: z.union([z.string().max(40), z.number()]).nullable(),
    pageForPosts: z.union([z.string().max(40), z.number()]).nullable(),
    usersCanRegister: z.boolean(),
    commentModeration: z.boolean(),
  })
  .partial();

router.get('/settings', requireRole('admin'), async (_req, res) => res.json(await settings()));

router.put('/settings', requireRole('admin'), async (req, res) => {
  const changes = settingsBody.parse(req.body);
  for (const [key, value] of Object.entries(changes)) await Setting.updateOne({ key }, { $set: { value } }, { upsert: true });
  res.json(await settings());
});

export default router;
