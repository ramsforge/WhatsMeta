interface BrandMarkProps {
  size?: number;
  className?: string;
}

/**
 * Digital Artifact brand emblem for WhatsMeta ("Monolith Dossier").
 * Flat geometric document monolith in warm limestone, deep graphite,
 * warm ivory, and muted terracotta.
 */
export function BrandMark({ size = 20, className = "" }: BrandMarkProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 256 256"
      width={size}
      height={size}
      fill="none"
      className={`shrink-0 ${className}`}
      aria-label="WhatsMeta Digital Artifact Emblem"
    >
      <path d="M32 16H160L208 64V224H32V16Z" fill="#CFC6B6" />
      <rect x="64" y="64" width="112" height="64" fill="#2D2F31" />
      <rect x="80" y="80" width="48" height="32" fill="#EFEAE0" />
      <rect x="144" y="80" width="16" height="32" fill="#B55D45" />
      <rect x="64" y="144" width="112" height="16" fill="#2D2F31" />
      <rect x="64" y="176" width="80" height="16" fill="#2D2F31" />
      <rect x="160" y="176" width="16" height="16" fill="#B55D45" />
    </svg>
  );
}
