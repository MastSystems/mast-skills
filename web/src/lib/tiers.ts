export type Tier = 1 | 2 | 3 | 4 | 5;

// Quantile boundaries: tier N covers nodes with rank-position percentile
// in [QUANTILES[N-1], QUANTILES[N]).
const QUANTILES = [0, 0.35, 0.6, 0.8, 0.93, 1];

/** Tier -> node box size. Shared by SpecNode, ComponentNode, and XRay layout. */
export const TIER_SIZE: Record<Tier, { w: number; h: number }> = {
  1: { w: 36, h: 36 },
  2: { w: 56, h: 40 },
  3: { w: 96, h: 52 },
  4: { w: 140, h: 64 },
  5: { w: 180, h: 80 },
};

/**
 * Map continuous PageRank scores to discrete tiers 1..5 by quantile.
 * Stable across corpus sizes: a 30-node and a 300-node graph both have
 * a meaningful tier 5.
 */
export function computeTiers(scores: Map<string, number>): Map<string, Tier> {
  if (scores.size === 0) return new Map();
  const sorted = [...scores.entries()].sort((a, b) => a[1] - b[1]);
  const N = sorted.length;
  const out = new Map<string, Tier>();
  for (let i = 0; i < N; i++) {
    const pct = (i + 1) / N; // position percentile, 1-indexed
    let tier: Tier = 1;
    for (let t = 1; t <= 5; t++) {
      if (pct <= QUANTILES[t]) {
        tier = t as Tier;
        break;
      }
    }
    out.set(sorted[i][0], tier);
  }
  return out;
}

export function edgeTier(srcTier: Tier, dstTier: Tier): Tier {
  return Math.ceil((srcTier + dstTier) / 2) as Tier;
}
