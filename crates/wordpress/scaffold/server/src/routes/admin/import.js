// Upload the JSON the Build WP Site Exporter plugin downloads (admins only): it's checked,
// converted into the seed's content files in a private temporary folder and loaded into the
// database. Items already here are kept as edited unless "update" is asked for. Login accounts
// are never imported.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Router } from 'express';
import multer from 'multer';
import { config } from '../../config.js';
import { HttpError } from '../../middleware/errors.js';
import { Media } from '../../models/index.js';
import { schema } from '../../lib/schema.js';
import { ImportError, MAX_IMPORT_BYTES, toSeedFiles, writeSeedFiles } from '../../lib/wpImport.js';
import { seed } from '../../seed/index.js';

const router = Router();
const upload = multer({
  storage: multer.diskStorage({}),
  limits: { fileSize: MAX_IMPORT_BYTES, files: 1, fields: 4 },
});
let running = false;

router.post('/', upload.single('file'), async (req, res) => {
  const file = req.file;
  if (!file) throw new HttpError(400, 'Choose the .json file the Build WP Site Exporter plugin downloaded.');
  if (running) {
    await fs.promises.rm(file.path, { force: true });
    throw new HttpError(409, 'Another import is already running. Wait for it to finish, then try again.');
  }
  running = true;
  const dir = await fs.promises.mkdtemp(path.join(os.tmpdir(), 'bwp-import-'));
  try {
    let raw;
    try {
      raw = JSON.parse(await fs.promises.readFile(file.path, 'utf8'));
    } catch {
      throw new HttpError(400, "The file isn't valid JSON. Upload the file exactly as the plugin downloaded it (buildwp-site-export-….json).");
    }
    let converted;
    try {
      converted = toSeedFiles(raw);
    } catch (e) {
      if (e instanceof ImportError) throw new HttpError(400, e.message);
      throw e;
    }
    raw = null;
    await writeSeedFiles(dir, converted.files);
    const update = req.body?.update === 'true';
    const report = await seed({ dir, update });
    const known = new Set(schema().types.map((t) => t.slug));
    const skippedTypes = converted.counts.types.filter((t) => !known.has(t));
    // The export carries addresses, not files: say how many pictures aren't on this server yet.
    let missingUploads = 0;
    for (const m of await Media.find({}, { url: 1 }).lean()) {
      const rel = m.url?.startsWith('/wp-content/uploads/') ? m.url.slice('/wp-content/uploads/'.length) : null;
      if (rel && !fs.existsSync(path.join(config.uploadsDir, rel))) missingUploads += 1;
    }
    res.json({ ok: true, update, counts: report?.counts ?? {}, exported: converted.counts, skippedTypes, missingUploads });
  } finally {
    running = false;
    await fs.promises.rm(dir, { recursive: true, force: true });
    await fs.promises.rm(file.path, { force: true });
  }
});

export default router;
