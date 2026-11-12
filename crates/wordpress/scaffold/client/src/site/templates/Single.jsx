import { Link } from 'react-router-dom';
import Comments from '../components/Comments.jsx';
import Html from '../components/Html.jsx';
import Layout from '../components/Layout.jsx';
import Media from '../components/Media.jsx';

// One post (or an item of any type): title, date, terms, content, comments.
export default function Single({ data }) {
  if (!data) return <Layout />;
  const date = data.publishedAt ? new Date(data.publishedAt) : null;
  return (
    <Layout>
      <article className={`post-${data.wpId ?? data.id} ${data.type} type-${data.type} status-publish`}>
        <header className="entry-header">
          <h1 className="entry-title">{data.title}</h1>
          <div className="entry-meta">
            {date && <time dateTime={date.toISOString()}>{date.toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' })}</time>}
            {data.authorName && <span className="byline"> by {data.authorName}</span>}
          </div>
        </header>
        {data.featuredMedia && <Media media={data.featuredMedia} className="post-thumbnail" />}
        <Html className="entry-content" html={data.content} />
        {data.terms?.length > 0 && (
          <footer className="entry-footer">
            {data.terms.map((t) => (
              <Link key={t._id} to={t.path ?? '#'} rel="tag" className={`term-${t.taxonomy}`}>
                {t.name}
              </Link>
            ))}
          </footer>
        )}
      </article>
      {(data.commentStatus === 'open' || data.comments?.length > 0) && <Comments post={data} />}
    </Layout>
  );
}
