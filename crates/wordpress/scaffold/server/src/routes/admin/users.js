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

router.get('/', async (_req, res) => {
  const users = await User.find({}, { passwordHash: 0, tokenVersion: 0 }).sort({ createdAt: 1 }).lean();
  res.json({ items: users });
});

router.post('/', async (req, res) => {
  const input = z.object({ name: z.string().trim().min(1).max(100), email: z.string().trim().toLowerCase().email().max(200), role, password: z.string().min(12, 'Use at least 12 characters.').max(200) }).parse(req.body);
  if (await User.exists({ email: input.email })) throw new HttpError(409, 'A user with this email already exists.');
  const user = await User.create({ name: input.name, email: input.email, role: input.role, passwordHash: await bcrypt.hash(input.password, 12) });
  res.status(201).json(user.toJSON());
});

async function otherAdmins(id) {
  return User.countDocuments({ role: 'admin', status: 'active', _id: { $ne: id } });
}

router.put('/:id', async (req, res) => {
  const user = await User.findById(objectId.parse(req.params.id));
  if (!user) throw new HttpError(404, 'Not found');
  const input = z.object({ name: z.string().trim().min(1).max(100), role, status: z.enum(['active', 'disabled']), password: z.string().min(12, 'Use at least 12 characters.').max(200) }).partial().parse(req.body);
  const losingAdmin = user.role === 'admin' && ((input.role && input.role !== 'admin') || input.status === 'disabled');
  if (losingAdmin && (await otherAdmins(user._id)) === 0) throw new HttpError(400, 'The site needs at least one active admin.');
  if (String(user._id) === req.user.id && (input.status === 'disabled' || (input.role && input.role !== 'admin'))) throw new HttpError(400, "You can't demote or disable yourself.");
  if (input.name !== undefined) user.name = input.name;
  if (input.role !== undefined) user.role = input.role;
  if (input.status !== undefined) user.status = input.status;
  if (input.password) {
    user.passwordHash = await bcrypt.hash(input.password, 12);
    user.tokenVersion = (user.tokenVersion ?? 0) + 1;
  }
  if (input.role !== undefined || input.status === 'disabled') user.tokenVersion = (user.tokenVersion ?? 0) + 1;
  await user.save();
  res.json(user.toJSON());
});

router.delete('/:id', async (req, res) => {
  const user = await User.findById(objectId.parse(req.params.id));
  if (!user) throw new HttpError(404, 'Not found');
  if (String(user._id) === req.user.id) throw new HttpError(400, "You can't delete yourself.");
  if (user.role === 'admin' && (await otherAdmins(user._id)) === 0) throw new HttpError(400, 'The site needs at least one active admin.');
  await user.deleteOne();
  res.json({ deleted: true });
});

export default router;
