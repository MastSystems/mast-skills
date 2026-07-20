// Domain → swatch mapping for the X-Ray graph's halo/orb tinting.
//
// Domains are corpus-driven (one per `.march` file) and can be added,
// renamed, or split at any time without a frontend change. The color
// for a given domain id is therefore derived from a stable hash of the
// id string rather than a hardcoded table — every domain gets a
// distinct, deterministic swatch with no maintenance burden.
//
// Saturation/lightness are clamped to the muted palette that fits the
// dark X-Ray theme; hue is the only thing that varies between domains.

const SATURATION = 38; // percent — muted enough to read against the dark bg
const LIGHTNESS = 60;  // percent — visible without blowing out

// FNV-1a 32-bit hash. Tiny, dependency-free, good enough for hue bucketing.
function hash32(s: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

export const DOMAIN_FALLBACK = "#f0e9d6";

export function domainColor(domain: string | undefined): string {
  if (domain === undefined || domain === "") return DOMAIN_FALLBACK;
  const hue = hash32(domain) % 360;
  return `hsl(${hue}, ${SATURATION}%, ${LIGHTNESS}%)`;
}
