import Html from '../components/Html.jsx';
import Layout from '../components/Layout.jsx';
import Media from '../components/Media.jsx';

// A page: its title and content.
export default function Page({ data }) {
  if (!data) return <Layout />;
  return (
    <Layout>
      <article className={`page type-page post-${data.wpId ?? data.id} status-publish`}>
        <header className="entry-header">
          <h1 className="entry-title">{data.title}</h1>
        </header>
        {data.featuredMedia && <Media media={data.featuredMedia} className="post-thumbnail" />}
        <Html className="entry-content" html={data.content} />
      </article>
    </Layout>
  );
}
