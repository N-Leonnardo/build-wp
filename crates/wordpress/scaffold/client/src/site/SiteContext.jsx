import { createContext, useContext, useEffect, useState } from 'react';
import { api } from '../shared/api.js';

// The site's title, settings and menus, fetched once.
const SiteContext = createContext({ site: null, menus: { locations: {}, menus: [] }, user: null, setUser: () => {} });

export function SiteProvider({ children }) {
  const [site, setSite] = useState(null);
  const [menus, setMenus] = useState({ locations: {}, menus: [] });
  const [user, setUser] = useState(null);
  useEffect(() => {
    api('/api/site').then(setSite).catch(() => setSite({ title: document.title }));
    api('/api/menus').then(setMenus).catch(() => {});
    api('/api/auth/me').then((r) => setUser(r.user)).catch(() => {});
  }, []);
  return <SiteContext.Provider value={{ site, menus, user, setUser }}>{children}</SiteContext.Provider>;
}

export const useSite = () => useContext(SiteContext);

/// A menu by theme location (`primary`) or by slug, with its items nested.
export function useMenu(locationOrSlug) {
  const { menus } = useSite();
  const slug = menus.locations?.[locationOrSlug] ?? locationOrSlug;
  const menu = menus.menus?.find((m) => m.slug === slug || m.id === slug) ?? (locationOrSlug ? null : menus.menus?.[0]);
  if (!menu) return [];
  const byParent = new Map();
  for (const item of menu.items) {
    const key = item.parent || 0;
    if (!byParent.has(key)) byParent.set(key, []);
    byParent.get(key).push(item);
  }
  const build = (parent) => (byParent.get(parent) ?? []).map((i) => ({ ...i, children: build(i.wpId) }));
  return build(0);
}
