// Users and roles (admins only): admin, editor, author, member. The last admin can't be removed
// or demoted, and nobody can lock themselves out.
import bcrypt from 'bcryptjs';
import { Router } from 'express';
import { z } from 'zod';
import { HttpError } from '../../middleware/errors.js';
import { User } from '../../models/index.js';

const router = Router();
const objectId = z.string().regex(/^[a-f0-9]{24}$/);
const role = z.enum(['admin', 'editor', 'author', 'member']);
const email = z.string().trim().toLowerCase().email().max(200);
const status = z.enum(['active', 'disabled']);
const password = z.string().min(12, 'Use at least 12 characters.').max(200);
const account = z.object({ name: z.string().trim().min(1).max(100), email, role, status });

// The scaffold runs one Node API process. Serialise account mutations, including a fresh actor
// check, so two simultaneous admin requests cannot demote/delete each other and strand the site.
// Multi-process deployments must replace this with a Mongo transaction + shared guard document.
let mutations = Promise.resolve();
function mutate(req, operation) {
  const task = mutations.then(async () => {
    const actor = await User.findById(req.user.id).lean();
    if (!actor || actor.status !== 'active' || (actor.tokenVersion ?? 0) !== req.sessionVersion) throw new HttpError(401, 'Your session has changed. Sign in again.');
    if (actor.role !== 'admin') throw new HttpError(403, 'Only administrators can manage users.');
    return operation();
  });
  mutations = task.catch(() => {});
  return task;
}

router.get('/', async (_req, res) => {
  const users = await User.find({}, { passwordHash: 0, tokenVersion: 0 }).sort({ createdAt: 1 }).lean();
  res.json({ items: users });
});

router.post('/', async (req, res) => {
  const input = account.extend({ status: status.default('active'), password }).strict().parse(req.body);
  const passwordHash = await bcrypt.hash(input.password, 12);
  const user = await mutate(req, async () => {
    if (await User.exists({ email: input.email })) throw new HttpError(409, 'A user with this email already exists.');
    return User.create({ name: input.name, email: input.email, role: input.role, status: input.status, passwordHash });
  });
  res.status(201).json(user.toJSON());
});

async function otherAdmins(id) {
  return User.countDocuments({ role: 'admin', status: 'active', _id: { $ne: id } });
}

router.put('/:id', async (req, res) => {
  objectId.parse(req.params.id);
  const input = account.extend({ password }).partial().strict().refine((value) => Object.keys(value).length > 0, 'Choose at least one account field to update.').parse(req.body);
  const passwordHash = input.password ? await bcrypt.hash(input.password, 12) : null;
  const updated = await mutate(req, async () => {
    const user = await User.findById(req.params.id);
    if (!user) throw new HttpError(404, 'Not found');
    const losingAdmin = user.role === 'admin' && user.status === 'active' && ((input.role && input.role !== 'admin') || input.status === 'disabled');
    if (losingAdmin && (await otherAdmins(user._id)) === 0) throw new HttpError(400, 'The site needs at least one active admin.');
    if (String(user._id) === req.user.id && (input.status === 'disabled' || (input.role && input.role !== 'admin'))) throw new HttpError(400, "You can't demote or disable yourself.");
    if (input.name !== undefined) user.name = input.name;
    if (input.email !== undefined && input.email !== user.email) {
      if (await User.exists({ email: input.email, _id: { $ne: user._id } })) throw new HttpError(409, 'A user with this email already exists.');
    }
    const revoke = Boolean(passwordHash) || (input.email !== undefined && input.email !== user.email) || (input.role !== undefined && input.role !== user.role) || (input.status !== undefined && input.status !== user.status);
    if (input.email !== undefined) user.email = input.email;
    if (input.role !== undefined) user.role = input.role;
    if (input.status !== undefined) user.status = input.status;
    if (passwordHash) user.passwordHash = passwordHash;
    if (revoke) user.tokenVersion = (user.tokenVersion ?? 0) + 1;
    await user.save();
    return user;
  });
  res.json(updated.toJSON());
});

router.delete('/:id', async (req, res) => {
  objectId.parse(req.params.id);
  await mutate(req, async () => {
    const user = await User.findById(req.params.id);
    if (!user) throw new HttpError(404, 'Not found');
    if (String(user._id) === req.user.id) throw new HttpError(400, "You can't delete yourself.");
    if (user.role === 'admin' && user.status === 'active' && (await otherAdmins(user._id)) === 0) throw new HttpError(400, 'The site needs at least one active admin.');
    await user.deleteOne();
  });
  res.json({ deleted: true });
});

export default router;
