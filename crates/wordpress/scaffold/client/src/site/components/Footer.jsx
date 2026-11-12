import { useSite } from '../SiteContext.jsx';
import Menu from './Menu.jsx';

export default function Footer() {
  const { site } = useSite();
  return (
    <footer id="colophon" className="site-footer">
      <nav className="footer-navigation" aria-label="Footer">
        <Menu location="footer" />
      </nav>
      <div className="site-info">
        © {new Date().getFullYear()} {site?.title}
      </div>
    </footer>
  );
}
