import BuildWpLogo from './BuildWpLogo.jsx';
import Icon from './Icon.jsx';

export default function AuthLayout({ children, setup = false }) {
  return <div className="adm-auth">
    <header className="adm-auth-header"><BuildWpLogo /><a href="/">Back to site <Icon name="external" /></a></header>
    <main className="adm-auth-main">
      <section className="adm-auth-story">
        <span className="adm-eyebrow">YOUR SITE. YOUR WORKSPACE.</span>
        <h1>A fresh home<br />for your content.</h1>
        <p>Publish with confidence. Keep your pages, media, and team together in one thoughtfully simple workspace.</p>
        <div className="adm-auth-art" aria-hidden="true"><div /><div /><div /><span>build<br /><b>something great.</b></span></div>
        <span className="adm-inline">Powered by Build WP · React + Node</span>
      </section>
      <section className="adm-auth-panel" aria-label={setup ? 'Create first administrator' : 'Sign in'}>{children}</section>
    </main>
    <footer className="adm-auth-footer"><BuildWpLogo compact /><span>A workspace built around your website.</span></footer>
  </div>;
}