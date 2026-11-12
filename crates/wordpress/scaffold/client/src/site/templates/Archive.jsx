import Layout from '../components/Layout.jsx';
import Pagination from '../components/Pagination.jsx';
import PostList from '../components/PostList.jsx';

// Any list: the blog, a type's archive, a category, tag or taxonomy term, an author, a date.
export default function Archive({ title, data }) {
  const heading = data?.term?.name ?? data?.type?.label ?? data?.author?.name ?? data?.page?.title ?? title;
  return (
    <Layout>
      {heading && (
        <header className="page-header">
          <h1 className="page-title">{heading}</h1>
          {data?.term?.description && <div className="archive-description">{data.term.description}</div>}
        </header>
      )}
      <PostList items={data?.items ?? []} />
      <Pagination pagination={data?.pagination} />
    </Layout>
  );
}
