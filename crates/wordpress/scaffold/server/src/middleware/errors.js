// Errors as JSON, without stack traces or internals in production.
import { config } from '../config.js';

export class HttpError extends Error {
  constructor(status, message, details) {
    super(message);
    this.status = status;
    this.details = details;
  }
}

export function notFound(_req, res) {
  res.status(404).json({ error: 'Not found' });
}

export function errorHandler(err, _req, res, _next) {
  if (err?.name === 'ZodError') {
    return res.status(400).json({ error: 'Invalid input', details: err.issues.map((i) => ({ path: i.path.join('.'), message: i.message })) });
  }
  if (err?.name === 'MulterError') {
    return res.status(400).json({ error: err.code === 'LIMIT_FILE_SIZE' ? 'The file is too large.' : 'The upload was refused.' });
  }
  if (err?.code === 11000) {
    return res.status(409).json({ error: 'That already exists.', details: Object.keys(err.keyValue ?? {}) });
  }
  if (err?.type === 'entity.too.large') {
    return res.status(413).json({ error: 'The request is too large.' });
  }
  const status = Number(err?.status) >= 400 && Number(err?.status) < 600 ? Number(err.status) : 500;
  if (status >= 500) console.error(err);
  res.status(status).json({ error: status >= 500 && config.production ? 'Something went wrong.' : err?.message ?? 'Error', details: err?.details });
}

/// Wrap an async route so its rejection reaches the error handler (Express 5 does this too).
export const wrap = (fn) => (req, res, next) => Promise.resolve(fn(req, res, next)).catch(next);
