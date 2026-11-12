import { Link, useLocation } from 'react-router-dom';

// Numbered pages, at WordPress's addresses (/category/news/page/2/).
export default function Pagination({ pagination }) {
  const { pathname, search } = useLocation();
  if (!pagination || pagination.pages <= 1) return null;
  const base = pathname.replace(/\/page\/\d+\/?$/, '').replace(/\/$/, '');
  const href = (n) => (n === 1 ? `${base}/` : `${base}/page/${n}/`) + search;
  const { page, pages } = pagination;
  return (
    <nav className="navigation pagination" aria-label="Posts">
      <div className="nav-links">
        {page > 1 && (
          <Link className="prev page-numbers" to={href(page - 1)}>
            Previous
          </Link>
        )}
        {Array.from({ length: pages }, (_, i) => i + 1)
          .filter((n) => n === 1 || n === pages || Math.abs(n - page) <= 2)
          .map((n) =>
            n === page ? (
              <span key={n} aria-current="page" className="page-numbers current">
                {n}
              </span>
            ) : (
              <Link key={n} className="page-numbers" to={href(n)}>
                {n}
              </Link>
            ),
          )}
        {page < pages && (
          <Link className="next page-numbers" to={href(page + 1)}>
            Next
          </Link>
        )}
      </div>
    </nav>
  );
}
