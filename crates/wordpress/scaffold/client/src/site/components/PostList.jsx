import { Link } from 'react-router-dom';
import Html from './Html.jsx';
import Media from './Media.jsx';

// A list of items as cards: image, title, date, excerpt.
export default function PostList({ items }) {
  return (
    <div className="posts">
      {items.map((p) => (
        <article key={p.id} className={`post-${p.wpId ?? p.id} ${p.type} type-${p.type} status-publish`}>
          {p.featuredMedia && (
            <Link to={p.path} className="post-thumbnail" aria-hidden="true" tabIndex={-1}>
              <Media media={p.featuredMedia} size="medium_large" />
            </Link>
          )}
          <header className="entry-header">
            <h2 className="entry-title">
              <Link to={p.path} rel="bookmark">
                {p.title}
              </Link>
            </h2>
            {p.publishedAt && <time dateTime={p.publishedAt}>{new Date(p.publishedAt).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' })}</time>}
          </header>
          {p.excerpt && <Html className="entry-summary" html={p.excerpt} />}
        </article>
      ))}
    </div>
  );
}
