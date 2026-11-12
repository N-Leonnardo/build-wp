import { Link, useLocation } from 'react-router-dom';
import { useMenu } from '../SiteContext.jsx';

const internal = (url) => url.startsWith('/') && !url.startsWith('//');

function Item({ item, current }) {
  const active = internal(item.url) && current === item.url;
  const classes = ['menu-item', `menu-item-${item.wpId ?? ''}`, ...(item.classes ?? []), item.children.length ? 'menu-item-has-children' : '', active ? 'current-menu-item' : ''].filter(Boolean).join(' ');
  const label = item.title;
  return (
    <li className={classes}>
      {internal(item.url) ? (
        <Link to={item.url} aria-current={active ? 'page' : undefined}>
          {label}
        </Link>
      ) : (
        <a href={item.url} target={item.target || undefined} rel={item.target === '_blank' ? 'noopener noreferrer' : undefined}>
          {label}
        </a>
      )}
      {item.children.length > 0 && (
        <ul className="sub-menu">
          {item.children.map((c) => (
            <Item key={c.wpId ?? c.url} item={c} current={current} />
          ))}
        </ul>
      )}
    </li>
  );
}

// A WordPress menu by its theme location (primary, footer…) or slug, with WordPress's classes.
export default function Menu({ location, className = 'menu' }) {
  const items = useMenu(location);
  const { pathname } = useLocation();
  if (!items.length) return null;
  return (
    <ul className={className}>
      {items.map((i) => (
        <Item key={i.wpId ?? i.url} item={i} current={pathname} />
      ))}
    </ul>
  );
}
