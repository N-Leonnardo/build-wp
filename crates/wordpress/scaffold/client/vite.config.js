import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

const api = process.env.API_URL ?? `http://127.0.0.1:${process.env.PORT ?? 4000}`;
const here = (p) => fileURLToPath(new URL(p, import.meta.url));

/// /wp-content/uploads/: the site's own copy in public/ (or dist/) first, else the server's media library.
function uploads(dir) {
  const root = here(dir);
  const own = (req) => {
    const path = decodeURIComponent((req.url ?? '').split('?')[0]);
    return !path.includes('..') && existsSync(root + path) ? req.url : undefined;
  };
  return { target: api, bypass: own };
}

/// In development, /admin/<anything> opens the admin portal (the site answers everything else).
function adminFallback() {
  return {
    name: 'admin-fallback',
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        const url = req.url ?? '';
        const pathOnly = url.split('?')[0];
        if ((pathOnly === '/admin' || pathOnly.startsWith('/admin/')) && !pathOnly.slice(7).includes('.')) req.url = '/admin/index.html';
        next();
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), adminFallback()],
  server: {
    port: Number(process.env.CLIENT_PORT ?? 5173),
    proxy: { '/api': api, '/wp-content/uploads': uploads('./public') },
  },
  preview: { proxy: { '/api': api, '/wp-content/uploads': uploads('./dist') } },
  build: {
    rollupOptions: {
      input: { site: here('./index.html'), admin: here('./admin/index.html') },
    },
  },
});
