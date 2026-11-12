import { Link } from 'react-router-dom';
import { useSite } from '../SiteContext.jsx';
import Menu from './Menu.jsx';

export default function Header() {
  const { site } = useSite();
  return (
    <header id="masthead" className="site-header">
      <div className="site-branding">
        {site?.logo ? (
          <Link to="/" className="custom-logo-link" rel="home">
            <img src={site.logo} alt={site?.title ?? ''} className="custom-logo" />
          </Link>
        ) : (
          <p className="site-title">
            <Link to="/" rel="home">
              {site?.title}
            </Link>
          </p>
        )}
        {site?.tagline && <p className="site-description">{site.tagline}</p>}
      </div>
      <nav id="site-navigation" className="main-navigation" aria-label="Primary">
        <Menu location="primary" />
      </nav>
    </header>
  );
}
