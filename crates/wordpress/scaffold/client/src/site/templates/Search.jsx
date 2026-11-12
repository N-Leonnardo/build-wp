import Layout from '../components/Layout.jsx';
import Pagination from '../components/Pagination.jsx';
import PostList from '../components/PostList.jsx';
import SearchForm from '../components/SearchForm.jsx';

export default function Search({ data }) {
  const items = data?.items ?? [];
  return (
    <Layout>
      <header className="page-header">
        <h1 className="page-title">
          Search results for: <span>{data?.query}</span>
        </h1>
      </header>
      {items.length ? <PostList items={items} /> : <p>Sorry, but nothing matched your search terms. Please try again with some different keywords.</p>}
      <SearchForm />
      <Pagination pagination={data?.pagination} />
    </Layout>
  );
}
