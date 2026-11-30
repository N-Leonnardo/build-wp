// Calls to the API from the site and the admin portal: same-origin cookies, JSON, and the CSRF
// token (from its cookie) on every change.
function csrfToken() {
  const m = document.cookie.match(/(?:^|;\s*)bwp_csrf=([^;]+)/);
  return m ? decodeURIComponent(m[1]) : null;
}

export class ApiError extends Error {
  constructor(status, body) {
    super(body?.error ?? `Request failed (${status})`);
    this.status = status;
    this.body = body;
  }
}

export async function api(path, { method = 'GET', body, signal, form } = {}) {
  const headers = { Accept: 'application/json' };
  if (method !== 'GET' && method !== 'HEAD') {
    const token = csrfToken();
    if (token) headers['X-CSRF-Token'] = token;
  }
  let payload;
  if (form) payload = form;
  else if (body !== undefined) {
    headers['Content-Type'] = 'application/json';
    payload = JSON.stringify(body);
  }
  const res = await fetch(path, { method, headers, body: payload, signal, credentials: 'same-origin' });
  const isJson = res.headers.get('content-type')?.includes('application/json');
  const data = isJson ? await res.json() : await res.text();
  if (res.status === 401 && path.startsWith('/api/admin/')) window.dispatchEvent(new Event('bwp:session-expired'));
  if (!res.ok) throw new ApiError(res.status, isJson ? data : { error: String(data).slice(0, 200) });
  return data;
}
