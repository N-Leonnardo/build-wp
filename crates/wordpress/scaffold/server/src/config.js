// Settings from the environment (and .env in the project or server folder).
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
export const serverRoot = path.resolve(here, '..');
export const projectRoot = path.resolve(serverRoot, '..');

for (const file of [path.join(serverRoot, '.env'), path.join(projectRoot, '.env')]) {
  if (fs.existsSync(file) && typeof process.loadEnvFile === 'function') {
    try {
      process.loadEnvFile(file);
    } catch {
      console.warn(`[config] couldn't read ${file}`);
    }
  }
}

const env = process.env;
const production = env.NODE_ENV === 'production';

function mongoUri() {
  if (env.MONGODB_URI) return env.MONGODB_URI;
  if (env.MONGO_HOST) {
    const user = env.MONGO_USER ? encodeURIComponent(env.MONGO_USER) : '';
    const auth = user ? `${user}:${encodeURIComponent(env.MONGO_PASSWORD ?? '')}@` : '';
    const db = encodeURIComponent(env.MONGO_DB ?? 'site');
    return `mongodb://${auth}${env.MONGO_HOST}/${db}${user ? '?authSource=admin' : ''}`;
  }
  return 'mongodb://127.0.0.1:27017/__SITE_SLUG__';
}

let jwtSecret = env.JWT_SECRET ?? '';
if (jwtSecret.length < 32) {
  if (production) {
    throw new Error('JWT_SECRET must be a random string of at least 32 characters in production (openssl rand -hex 32).');
  }
  jwtSecret = crypto.randomBytes(32).toString('hex');
  if (env.NODE_ENV !== 'test') {
    console.warn('[config] JWT_SECRET is not set: using a random one, so logins end when the server restarts.');
  }
}

export const config = {
  production,
  port: Number(env.PORT ?? 4000),
  mongoUri: mongoUri(),
  jwtSecret,
  publicUrl: env.PUBLIC_URL ?? 'http://localhost:5173',
  uploadsDir: path.resolve(serverRoot, env.UPLOADS_DIR ?? 'uploads'),
  seedUploadsDir: path.resolve(serverRoot, env.SEED_UPLOADS_DIR ?? 'uploads'),
  contentDir: path.resolve(projectRoot, env.CONTENT_DIR ?? 'content'),
  clientDist: path.resolve(projectRoot, env.CLIENT_DIST ?? 'client/dist'),
  seedOnStart: env.SEED_ON_START === 'true',
  trustProxy: env.TRUST_PROXY ? Number(env.TRUST_PROXY) || env.TRUST_PROXY : false,
  maxUploadBytes: Number(env.MAX_UPLOAD_MB ?? 20) * 1024 * 1024,
  smtp: {
    host: env.SMTP_HOST || '',
    port: Number(env.SMTP_PORT ?? 587),
    user: env.SMTP_USER || '',
    password: env.SMTP_PASSWORD || '',
    from: env.MAIL_FROM || '',
    to: env.MAIL_TO || '',
  },
};
