// Keys starting with `$` or containing `.` are removed from bodies and queries, so a request can't
// smuggle MongoDB operators ({"email": {"$ne": ""}}) into a query.
function clean(value, depth = 0) {
  if (depth > 20 || value === null || typeof value !== 'object') return value;
  if (Array.isArray(value)) return value.map((v) => clean(v, depth + 1));
  const out = {};
  for (const [k, v] of Object.entries(value)) {
    if (k.startsWith('$') || k.includes('.') || k === '__proto__' || k === 'constructor' || k === 'prototype') continue;
    out[k] = clean(v, depth + 1);
  }
  return out;
}

export function stripOperators(req, _res, next) {
  if (req.body && typeof req.body === 'object') req.body = clean(req.body);
  // Express 5's req.query is a getter: replace it with a cleaned copy.
  const query = clean({ ...req.query });
  Object.defineProperty(req, 'query', { value: query, writable: true, configurable: true, enumerable: true });
  next();
}

export { clean };
