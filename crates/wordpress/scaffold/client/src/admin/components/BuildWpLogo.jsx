import { useId } from 'react';

// Original Build WP identity, adapted from assets/app-icon/build-wp-source.svg.
// Inline SVG keeps generated sites independent of the desktop application's asset paths.
export default function BuildWpLogo({ compact = false, className = '' }) {
  const gradient = useId();
  return (
    <span className={`adm-logo ${className}`}>
      <svg viewBox="0 0 512 512" width="44" height="44" role="img" aria-label="Build WP">
        <defs><linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#6366f1" /><stop offset="1" stopColor="#4338ca" /></linearGradient></defs>
        <rect width="512" height="512" rx="110" fill={`url(#${gradient})`} />
        <text x="256" y="250" textAnchor="middle" fontFamily="'DM Sans', Arial, sans-serif" fontWeight="700" fontSize="148" letterSpacing="-5" fill="white">build</text>
        <rect x="161" y="296" width="190" height="120" rx="30" fill="white" />
        <text x="256" y="388" textAnchor="middle" fontFamily="'DM Sans', Arial, sans-serif" fontWeight="700" fontSize="112" letterSpacing="-3" fill="#4338ca">wp</text>
      </svg>
      {!compact && <span className="adm-logo-copy"><strong>Build WP</strong><small>CONTENT WORKSPACE</small></span>}
    </span>
  );
}