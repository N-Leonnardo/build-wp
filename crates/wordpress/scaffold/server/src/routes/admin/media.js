// The media library: list, upload (images, PDFs, audio and video only, size-capped, stored under
// a generated name), edit the text, delete.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { Router } from 'express';
import multer from 'multer';
import { z } from 'zod';
import { config } from '../../config.js';
import { requireRole } from '../../middleware/auth.js';
import { HttpError } from '../../middleware/errors.js';
import { Content, Media } from '../../models/index.js';
import { slugify } from '../../lib/html.js';

const router = Router();
const objectId = z.string().regex(/^[a-f0-9]{24}$/);

/// What may be uploaded: the type the browser says, and an extension that matches it.
const ALLOWED = {
  'image/jpeg': ['.jpg', '.jpeg'],
  'image/png': ['.png'],
  'image/gif': ['.gif'],
  'image/webp': ['.webp'],
  'image/avif': ['.avif'],
  'application/pdf': ['.pdf'],
  'video/mp4': ['.mp4'],
  'video/webm': ['.webm'],
  'audio/mpeg': ['.mp3'],
  'audio/wav': ['.wav'],
  'audio/ogg': ['.ogg'],
};

/// The first bytes each type starts with (the browser's word isn't enough).
function looksLike(mime, head) {
  const starts = (...bytes) => bytes.every((b, i) => head[i] === b);
  const ascii = (offset, text) => head.subarray(offset, offset + text.length).toString('latin1') === text;
  switch (mime) {
    case 'image/jpeg':
      return starts(0xff, 0xd8, 0xff);
    case 'image/png':
      return starts(0x89, 0x50, 0x4e, 0x47);
    case 'image/gif':
      return ascii(0, 'GIF8');
    case 'image/webp':
      return ascii(0, 'RIFF') && ascii(8, 'WEBP');
    case 'image/avif':
      return ascii(4, 'ftyp');
    case 'application/pdf':
      return ascii(0, '%PDF');
    case 'video/mp4':
      return ascii(4, 'ftyp');
    case 'video/webm':
      return starts(0x1a, 0x45, 0xdf, 0xa3);
    case 'audio/mpeg':
      return ascii(0, 'ID3') || starts(0xff);
    case 'audio/wav':
      return ascii(0, 'RIFF') && ascii(8, 'WAVE');
    case 'audio/ogg':
      return ascii(0, 'OggS');
    default:
      return false;
  }
}

const upload = multer({
  storage: multer.memoryStorage(),
  limits: { fileSize: config.maxUploadBytes, files: 1, fields: 10 },
  fileFilter: (_req, file, cb) => {
    const ext = path.extname(file.originalname).toLowerCase();
    cb(null, Boolean(ALLOWED[file.mimetype]?.includes(ext)));
  },
});

router.get('/', async (req, res) => {
  const q = z
    .object({ page: z.coerce.number().int().min(1).default(1), perPage: z.coerce.number().int().min(1).max(200).default(60), search: z.string().max(200).optional(), kind: z.enum(['image', 'video', 'audio', 'application']).optional() })
    .parse(req.query);
  const filter = {};
  if (q.search) filter.$or = [{ title: { $regex: q.search.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), $options: 'i' } }, { filename: { $regex: q.search.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), $options: 'i' } }];
  if (q.kind) filter.mimeType = { $regex: `^${q.kind}/` };
  const [total, items] = await Promise.all([Media.countDocuments(filter), Media.find(filter).sort({ createdAt: -1 }).skip((q.page - 1) * q.perPage).limit(q.perPage).lean()]);
  res.json({ items, pagination: { page: q.page, perPage: q.perPage, total, pages: Math.max(1, Math.ceil(total / q.perPage)) } });
});

router.post('/', upload.single('file'), async (req, res) => {
  const file = req.file;
  if (!file) throw new HttpError(400, 'Choose an image, PDF, audio or video file (others are refused).');
  if (!looksLike(file.mimetype, file.buffer.subarray(0, 16))) throw new HttpError(400, "The file's contents don't match its type.");
  const now = new Date();
  const folder = path.join(String(now.getUTCFullYear()), String(now.getUTCMonth() + 1).padStart(2, '0'));
  const ext = path.extname(file.originalname).toLowerCase();
  const base = slugify(path.basename(file.originalname, path.extname(file.originalname))).slice(0, 80);
  const name = `${base}-${crypto.randomBytes(4).toString('hex')}${ext}`;
  const dir = path.join(config.uploadsDir, folder);
  await fs.promises.mkdir(dir, { recursive: true });
  await fs.promises.writeFile(path.join(dir, name), file.buffer, { flag: 'wx' });
  const media = await Media.create({
    url: `/wp-content/uploads/${folder.split(path.sep).join('/')}/${name}`,
    filename: name,
    mimeType: file.mimetype,
    size: file.size,
    title: base.replace(/-/g, ' '),
    alt: String(req.body?.alt ?? '').slice(0, 500),
    uploadedBy: req.user._id,
  });
  res.status(201).json(media);
});

router.put('/:id', async (req, res) => {
  const media = await Media.findById(objectId.parse(req.params.id));
  if (!media) throw new HttpError(404, 'Not found');
  const input = z.object({ alt: z.string().max(500), title: z.string().max(500), caption: z.string().max(5000) }).partial().parse(req.body);
  Object.assign(media, input);
  await media.save();
  res.json(media);
});

router.delete('/:id', requireRole('editor'), async (req, res) => {
  const media = await Media.findById(objectId.parse(req.params.id));
  if (!media) throw new HttpError(404, 'Not found');
  const rel = media.url.replace(/^\/wp-content\/uploads\//, '');
  const file = path.resolve(config.uploadsDir, rel);
  // Only ever delete inside the uploads folder.
  if (file.startsWith(path.resolve(config.uploadsDir) + path.sep)) {
    await fs.promises.rm(file, { force: true });
    for (const size of Object.values(media.sizes ?? {})) {
      const sizeFile = path.resolve(config.uploadsDir, String(size?.url ?? '').replace(/^\/wp-content\/uploads\//, ''));
      if (size?.url && sizeFile.startsWith(path.resolve(config.uploadsDir) + path.sep)) await fs.promises.rm(sizeFile, { force: true });
    }
  }
  await Content.updateMany({ featuredMedia: media._id }, { $set: { featuredMedia: null } });
  await media.deleteOne();
  res.json({ deleted: true });
});

export default router;
