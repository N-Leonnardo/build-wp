// Sessions: a signed token in an httpOnly cookie, and a CSRF token (double submit) that every
// changing request from a signed-in browser must echo in the X-CSRF-Token header.
import crypto from 'node:crypto';
import jwt from 'jsonwebtoken';
import { config } from '../config.js';
import { User } from '../models/index.js';
import { HttpError } from './errors.js';

export const SESSION_COOKIE = 'bwp_session';
export const CSRF_COOKIE = 'bwp_csrf';
const WEEK = 7 * 24 * 3600 * 1000;

/// Who may do what in the admin portal.
export const ROLES = ['admin', 'editor', 'author', 'member'];
export const STAFF = ['admin', 'editor', 'author'];
const RANK = { member: 0, author: 1, editor: 2, admin: 3 };

export function atLeast(user, role) {
  return Boolean(user) && (RANK[user.role] ?? -1) >= RANK[role];
}

function cookieOptions(httpOnly) {
  return { httpOnly, sameSite: 'lax', secure: config.production && config.publicUrl.startsWith('https://'), path: '/', maxAge: WEEK };
}

export function startSession(res, user) {
  const token = jwt.sign({ sub: String(user._id), v: user.tokenVersion ?? 0 }, config.jwtSecret, { expiresIn: '7d', algorithm: 'HS256' });
  const csrf = crypto.randomBytes(24).toString('hex');
  res.cookie(SESSION_COOKIE, token, cookieOptions(true));
  res.cookie(CSRF_COOKIE, csrf, cookieOptions(false));
  return csrf;
}

export function endSession(res) {
  res.clearCookie(SESSION_COOKIE, { path: '/' });
  res.clearCookie(CSRF_COOKIE, { path: '/' });
}

/// Attach req.user when the session cookie is valid (and the user still active).
export async function loadUser(req, _res, next) {
  const token = req.cookies?.[SESSION_COOKIE];
  if (!token) return next();
  try {
    const claims = jwt.verify(token, config.jwtSecret, { algorithms: ['HS256'] });
    const user = await User.findById(claims.sub).lean();
    if (user && user.status === 'active' && (user.tokenVersion ?? 0) === claims.v) {
      req.user = { _id: user._id, id: String(user._id), name: user.name, email: user.email, role: user.role };
      req.sessionVersion = claims.v;
    }
  } catch {
    // An expired or forged token is the same as none.
  }
  next();
}

const SAFE = new Set(['GET', 'HEAD', 'OPTIONS']);

/// Changing requests from a signed-in browser must carry the CSRF token. (A stale or forged
/// session cookie carries no authority, so it doesn't need one.)
export function requireCsrf(req, _res, next) {
  if (SAFE.has(req.method) || !req.user) return next();
  const cookie = req.cookies?.[CSRF_COOKIE];
  const header = req.get('x-csrf-token');
  if (!cookie || !header || cookie.length !== header.length || !crypto.timingSafeEqual(Buffer.from(cookie), Buffer.from(header))) {
    return next(new HttpError(403, 'The security token is missing or out of date. Reload the page and try again.'));
  }
  next();
}

export function requireUser(req, _res, next) {
  if (!req.user) return next(new HttpError(401, 'Sign in first.'));
  next();
}

/// At least this role.
export const requireRole = (role) => (req, _res, next) => {
  if (!req.user) return next(new HttpError(401, 'Sign in first.'));
  if (!atLeast(req.user, role)) return next(new HttpError(403, "You don't have permission to do that."));
  next();
};
