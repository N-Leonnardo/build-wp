import Footer from './Footer.jsx';
import Header from './Header.jsx';

// The frame every template shares. Rebuild it from the original's rendered header and footer
// (see .build-wp/capture/) so the markup and classes match what its CSS expects.
export default function Layout({ children }) {
  return (
    <div id="page" className="site">
      <a className="skip-link screen-reader-text" href="#primary">
        Skip to content
      </a>
      <Header />
      <main id="primary" className="site-main">
        {children}
      </main>
      <Footer />
    </div>
  );
}
