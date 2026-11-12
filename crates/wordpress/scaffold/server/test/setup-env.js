// Runs before the app is imported: a test environment with empty content and its own uploads.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'bwp-test-'));
process.env.NODE_ENV = 'test';
process.env.CONTENT_DIR = path.join(tmp, 'content');
process.env.UPLOADS_DIR = path.join(tmp, 'uploads');
process.env.SEED_UPLOADS_DIR = path.join(tmp, 'seed-uploads');
process.env.JWT_SECRET = 'test-secret-that-is-at-least-32-characters-long';
fs.mkdirSync(process.env.CONTENT_DIR, { recursive: true });
