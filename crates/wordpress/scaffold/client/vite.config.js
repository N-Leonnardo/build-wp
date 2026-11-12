import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const api = process.env.API_URL ?? `http://127.0.0.1:${process.env.PORT ?? 4000}`;
const here = (p) => fileURLToPath(new URL(p, import.meta.url));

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
  plugins: [react(), adminFallback()],
  server: {
    port: Number(process.env.CLIENT_PORT ?? 5173),
    proxy: { '/api': api, '/wp-content/uploads': api },
  },
  preview: { proxy: { '/api': api, '/wp-content/uploads': api } },
  build: {
    rollupOptions: {
      input: { site: here('./index.html'), admin: here('./admin/index.html') },
    },
  },
});
