# X-Ray Graph Topology Analysis

Queried live from GraphQL (`xrayEdges`, `specs`, `components`) on 2026-05-22.
Re-run the snippet at the bottom of this file whenever the corpus grows significantly.

## Corpus snapshot

| Dimension | Value |
|-----------|-------|
| Spec nodes (L7) | 64 |
| Component nodes (L6) | 93 |
| Total nodes | 157 |
| Total edges | 2 106 |
| Unique node pairs with ≥1 edge | 719 |
| Connected components | 5 (153 in giant component, 4 isolated) |
| Domains | 15 |

## Edge kind breakdown

| Kind | Count | % | Nature |
|------|------:|---|--------|
| Targets | 1 061 | 50% | ambient — spec references another spec's rule targets |
| References | 398 | 19% | ambient — spec cites another spec's define/ref symbols |
| DependsOn | 255 | 12% | structural — explicit `Depends on:` header |
| attaches | 222 | 11% | architectural — spec is attached to an L6 component |
| Connects | 110 | 5% | architectural — L6 component-to-component connection |
| Cites | 57 | 3% | precise — rule-level citation with content pin |
| Extends | 3 | <1% | structural — spec inheritance |

**Key insight:** `Targets + References = 69%` of all edges. These are the hairball.
They are generated automatically from symbol resolution and create a dense web centred
on the specs with the most rules (`lint-per-file` alone has degree 274).
Removing them drops max degree from **274 → 35** (8× reduction) and makes the
graph readable at a glance.

## Degree distribution

| Percentile | Degree |
|-----------|-------:|
| min | 1 |
| p25 | 3 |
| median | 6 |
| p75 | 22 |
| p90 | 78 |
| max | 274 |
| mean | 25.7 |

The distribution is **highly right-skewed** (power-law-like). A handful of specs
accumulate most connections because they define symbols that every other spec references.

### Top hubs

| Node | Degree | Type |
|------|-------:|------|
| lint-per-file | 274 | spec |
| rust-rewrite | 257 | spec |
| lint-linker-verify | 205 | spec |
| lang-march | 204 | spec |
| cites | 200 | spec |
| custom-headers | 192 | spec |
| build-topology | 148 | spec |

All top hubs are specs, not components. Component max degree is ~21 (lang/Lexer).

## Pair-weight distribution

The layout uses aggregated pair weights (`weight = count of edges between a pair`).
The dynamic range is large: **weight=1 (55% of pairs) up to weight=29**.

| Weight | Pairs | % |
|--------|------:|---|
| 1 | 395 | 56% |
| 2–5 | 220 | 31% |
| 6–15 | 68 | 10% |
| 16–29 | 24 | 3% |

Heaviest pairs are all spec↔spec within the lint cluster:
`lint-linker-verify ↔ lint-per-file` (w=29), `lint-linker-phases ↔ lint-per-file` (w=23).

## Domain-level structure

15 domains; cross-domain edges slightly outnumber intra-domain (41% vs 39%, 20% unknown).
The graph is **not** naturally domain-separable — heavy cross-domain coupling means
the domain anchor forces in the layout need to be meaningful but not dominating.

| Domain | Components | Attached specs |
|--------|----------:|---------------:|
| cli | 16 | 17 |
| agent-experience | 11 | 9 |
| inspector | 12 | 1 |
| lang | 8 | 13 |
| lint | 7 | 18 |
| loop | 7 | 1 |
| release-ci | 8 | 2 |
| store | 2 | 7 |
| serve-web | 4 | 5 |
| inspect | 5 | 2 |
| internal | 5 | 3 |
| index | 3 | 4 |
| grammar | 2 | 4 |
| config | 1 | 4 |
| bench | 2 | 0 |

## Layout physics rationale

`web/src/lib/xrayLayout.ts` uses d3-force. Parameters chosen from this topology:

| Constant | Value | Reason |
|----------|------:|--------|
| `LINK_BASE_DISTANCE` | 320 | At weight=1 → 320px rest length. At weight=29 → 59px. Gives 5× spread between weakest and strongest pair. |
| `LINK_MAX_STRENGTH` | 0.7 | Caps very heavy pairs so the lint cluster doesn't collapse into a point. |
| `CHARGE_STRENGTH` | -480 | 2× the old value. Needed because high-weight pairs pull hard; charge must be strong enough to prevent collapse for unconnected pairs. |
| `CHARGE_DISTANCE_MAX` | 1000 | Acts over long range so isolated/weakly-connected nodes drift far. |
| `COLLIDE_RADIUS` | 22 | Smaller than before — macro separation is charge's job; collision just prevents exact overlap. |
| `CLUSTER_COMP_STRENGTH` | 0.30 | Components pulled toward domain planet. Stronger than before to keep domains visible despite cross-domain coupling. |
| `CLUSTER_SPEC_STRENGTH` | 0.22 | Specs pulled toward dominant domain planet. Weaker than components (specs span multiple domains). |
| `ANCHOR_R` | 340 | Domain planet orbit radius. Larger → more space between domain clusters. |

The link force uses `distance = LINK_BASE_DISTANCE / sqrt(weight)` and
`strength = min(0.08 * weight, LINK_MAX_STRENGTH)`. This is the key mechanic:
strongly-connected pairs form tight local clusters; weakly-connected nodes drift.

## Presets

Four presets live in `web/src/lib/presets.ts`. They are grounded in this analysis:

### Structure (`DependsOn + Extends + Connects`)
368 edges, max degree 35 (`rust-rewrite`). Shows explicit architectural intent:
who depends on whom, which specs inherit, which components connect.
Best for understanding the dependency DAG.

### Citations (`DependsOn + Cites + Extends`, L7 only)
315 edges, max degree 35 (`rust-rewrite`). Hides all components.
`Cites` edges are precise rule-level citations with content pins — the most
meaningful intellectual relationships between specs.
Best for spec authoring and understanding lineage.

### Domain Map (`attaches + Connects`)
332 edges, max degree 28 (`build-topology`). Shows the architectural layer:
which specs belong to which domain, which components are connected.
Best for understanding the L6 component graph and domain boundaries.

### Full Corpus (all 7 kinds)
2 106 edges, max degree 274 (`lint-per-file`). `lint-per-file` is the gravitational
centre because it defines the most rules that other specs reference/target.
Best for finding unexpected cross-domain connections or tracing symbol references.

## How to update this analysis

```python
import json, collections, urllib.request, urllib.parse

query = '{ specs { id status } components { id domain } xrayEdges { from to kind } }'
req = urllib.request.Request(
    'http://localhost:3030/graphql',
    data=json.dumps({'query': query}).encode(),
    headers={'Content-Type': 'application/json'},
)
d = json.load(urllib.request.urlopen(req))['data']

specs  = {s['id']: s for s in d['specs']}
comps  = {c['id']: c for c in d['components']}
edges  = d['xrayEdges']
nodes  = set(specs) | set(comps)

kind_counts = collections.Counter(e['kind'] for e in edges)
pair_weight = collections.Counter()
degree      = collections.Counter()
for e in edges:
    if e['from'] in nodes and e['to'] in nodes:
        pair_weight[tuple(sorted([e['from'], e['to']]))] += 1
        degree[e['from']] += 1
        degree[e['to']]   += 1

print('nodes:', len(nodes), ' edges:', len(edges))
print('kind counts:', dict(kind_counts.most_common()))
print('top hubs:', degree.most_common(5))
degs = sorted(degree.values())
n = len(degs)
print(f'degree p50={degs[n//2]} p90={degs[9*n//10]} max={degs[-1]}')
```

Run with `mast serve` on port 3030 first.
