import DOMPurify from 'dompurify';
import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useNavigate } from 'react-router-dom';
import { islands } from '../islands.js';

const PURIFY = { ADD_TAGS: ['iframe'], ADD_ATTR: ['target', 'allow', 'allowfullscreen', 'frameborder', 'loading', 'srcset', 'sizes'] };
let islandCount = 0;

// Stored HTML (post content, rich-text fields), sanitised again in the browser. Links to this
// site navigate without reloading, and plugin markup (forms, sliders…) is replaced by live React
// components ("islands", see ../islands.js).
export default function Html({ html, className, as: Tag = 'div' }) {
  const ref = useRef(null);
  const navigate = useNavigate();
  const clean = useMemo(() => DOMPurify.sanitize(String(html ?? ''), PURIFY), [html]);
  const [mounts, setMounts] = useState([]);

  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    const found = [];
    for (const island of islands) {
      for (const el of root.querySelectorAll(island.selector)) {
        // The original markup is cleared once; the component renders into the element.
        if (!el.dataset.bwpIsland) {
          el.dataset.bwpIsland = String((islandCount += 1));
          el.replaceChildren();
        }
        found.push({ el, Component: island.component, props: island.props(el), key: el.dataset.bwpIsland });
      }
    }
    setMounts(found);
  }, [clean]);

  const onClick = (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = e.target.closest?.('a[href]');
    if (!a || a.target === '_blank' || a.hasAttribute('download')) return;
    const url = new URL(a.href, window.location.href);
    if (url.origin !== window.location.origin || url.pathname.startsWith('/wp-content/') || url.pathname.startsWith('/admin')) return;
    if (url.pathname === window.location.pathname && url.hash) return;
    e.preventDefault();
    navigate(url.pathname + url.search + url.hash);
  };

  return (
    <>
      <Tag ref={ref} className={className} onClick={onClick} dangerouslySetInnerHTML={{ __html: clean }} />
      {mounts.map(({ el, Component, props, key }) => createPortal(<Component {...props} />, el, key))}
    </>
  );
}
