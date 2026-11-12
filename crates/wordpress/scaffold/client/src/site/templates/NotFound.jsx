import Layout from '../components/Layout.jsx';
import SearchForm from '../components/SearchForm.jsx';

export default function NotFound() {
  return (
    <Layout>
      <section className="error-404 not-found">
        <header className="page-header">
          <h1 className="page-title">Oops! That page can’t be found.</h1>
        </header>
        <div className="page-content">
          <p>It looks like nothing was found at this location. Maybe try a search?</p>
          <SearchForm />
        </div>
      </section>
    </Layout>
  );
}
