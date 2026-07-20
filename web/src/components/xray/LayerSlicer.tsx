import type { Layer } from "@/lib/xrayLayout";
import type { EdgeKind } from "@/domain";
import { EDGE_KINDS, XR_EDGE_COLOR, XR_EDGE_DASH, XR_EDGE_WIDTH } from "@/lib/edgeKinds";
import { PRESETS, type PresetId, type XRayPreset } from "@/lib/presets";
import { STATUS_FILL, STATUS_LABEL, LEGEND_STATUSES, READINESS_COLOR } from "@/lib/statusColors";

const LAYER_PIP: Record<string, string> = { L7: "#c4956a", L6: "#7da8bc" };
const LAYER_LABEL: Record<string, string> = { L7: "Specs", L6: "Components" };
const LAYERS: Layer[] = ["L7", "L6"];

export function LayerSlicer({
  visible,
  counts,
  onToggle,
  visibleEdges,
  edgeCounts,
  onToggleEdge,
  sameDomainOnly,
  onToggleSameDomainOnly,
  activePreset,
  onPreset,
  showCoherenceWarnings,
  onToggleCoherenceWarnings,
}: {
  visible: Record<string, boolean>;
  counts: Record<string, number>;
  onToggle: (layer: Layer) => void;
  visibleEdges: Record<EdgeKind, boolean>;
  edgeCounts: Record<EdgeKind, number>;
  onToggleEdge: (kind: EdgeKind) => void;
  sameDomainOnly: boolean;
  onToggleSameDomainOnly: () => void;
  activePreset: PresetId | null;
  onPreset: (preset: XRayPreset) => void;
  showCoherenceWarnings: boolean;
  onToggleCoherenceWarnings: () => void;
}) {
  return (
    <aside
      style={{
        position: "fixed", top: 44, left: 0, bottom: 30, width: 200,
        background: "rgba(13,15,26,0.82)", backdropFilter: "blur(8px)",
        borderRight: "1px solid var(--xr-hairline)",
        display: "flex", flexDirection: "column", overflow: "hidden",
        zIndex: 20,
      }}
    >
      {/* Presets */}
      <div style={{ padding: "12px 10px 8px", borderBottom: "1px solid var(--xr-hairline)" }}>
        <div style={{
          fontFamily: "'JetBrains Mono', monospace",
          fontSize: 8, letterSpacing: "0.18em",
          color: "var(--xr-text-3)", marginBottom: 7,
          textTransform: "uppercase",
        }}>
          presets
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {PRESETS.map((preset) => {
            const active = activePreset === preset.id;
            return (
              <button
                key={preset.id}
                onClick={() => onPreset(preset)}
                style={{
                  background: active ? "rgba(232,201,106,0.10)" : "transparent",
                  border: `1px solid ${active ? "rgba(232,201,106,0.45)" : "var(--xr-hairline)"}`,
                  borderRadius: 4,
                  padding: "5px 8px",
                  cursor: "pointer",
                  textAlign: "left",
                  color: active ? "var(--xr-accent)" : "var(--xr-text-2)",
                  transition: "all 120ms",
                }}
              >
                <div style={{
                  fontFamily: "'JetBrains Mono', monospace",
                  fontSize: 9, fontWeight: active ? 500 : 400,
                  letterSpacing: "0.06em",
                }}>
                  {preset.label}
                </div>
                <div style={{
                  fontFamily: "'JetBrains Mono', monospace",
                  fontSize: 7, letterSpacing: "0.08em",
                  color: active ? "rgba(232,201,106,0.6)" : "var(--xr-text-3)",
                  marginTop: 1,
                }}>
                  {preset.hint}
                </div>
                <div style={{
                  fontFamily: "'JetBrains Mono', monospace",
                  fontSize: 7, letterSpacing: "0.08em",
                  color: "rgba(122,186,141,0.85)",
                  marginTop: 2,
                  visibility: (active && sameDomainOnly) ? "visible" : "hidden",
                }}>
                  · same domain
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Same-domain-only: top-level scope toggle that encloses layers + edges */}
      <div style={{ display: "flex", flexDirection: "column", flex: 1, overflow: "hidden" }}>
        {/* Toggle header */}
        <button
          type="button"
          onClick={onToggleSameDomainOnly}
          style={{
            display: "flex", alignItems: "center", gap: 9,
            padding: "8px 14px", width: "100%",
            border: "none",
            borderBottom: `1px solid ${sameDomainOnly ? "rgba(122,186,141,0.3)" : "var(--xr-hairline)"}`,
            background: sameDomainOnly ? "rgba(122,186,141,0.06)" : "transparent",
            cursor: "pointer", transition: "150ms", flexShrink: 0,
            fontFamily: "var(--font-mono, 'JetBrains Mono', monospace)",
          }}
        >
          <span style={{
            fontSize: 8, letterSpacing: "0.22em", textTransform: "uppercase",
            color: sameDomainOnly ? "#7aba8d" : "var(--xr-text-3)",
            flex: 1, textAlign: "left", transition: "150ms",
          }}>
            same domain only
          </span>
          <span style={{
            width: 24, height: 13, borderRadius: 7, flexShrink: 0,
            border: `1px solid ${sameDomainOnly ? "rgba(122,186,141,0.5)" : "var(--xr-hairline-s)"}`,
            background: sameDomainOnly ? "rgba(122,186,141,0.2)" : "transparent",
            position: "relative", transition: "200ms", display: "inline-block",
          }}>
            <span style={{
              position: "absolute", top: 2,
              left: sameDomainOnly ? 13 : 2,
              width: 7, height: 7, borderRadius: "50%",
              background: sameDomainOnly ? "#7aba8d" : "var(--xr-text-3)",
              transition: "200ms",
            }}/>
          </span>
        </button>

        {/* Scoped content — left border tints green when filter is active */}
        <div style={{
          display: "flex", flexDirection: "column", flex: 1, overflow: "hidden",
          borderLeft: `2px solid ${sameDomainOnly ? "rgba(122,186,141,0.25)" : "transparent"}`,
          transition: "border-color 300ms",
        }}>
          {/* Layers section header */}
          <div style={{
            padding: "9px 14px 7px",
            fontSize: 8, letterSpacing: "0.28em", textTransform: "uppercase",
            color: "var(--xr-text-3)",
            borderBottom: "1px solid var(--xr-hairline)", flexShrink: 0,
          }}>
            Layers
          </div>

          {/* Layer toggle rows */}
          <div style={{ padding: "10px 12px", display: "flex", flexDirection: "column", gap: 6, borderBottom: "1px solid var(--xr-hairline)", flexShrink: 0 }}>
            {LAYERS.map((layer) => {
              const on = visible[layer] !== false;
              return (
                <button
                  key={layer}
                  type="button"
                  onClick={() => onToggle(layer)}
                  style={{
                    display: "flex", alignItems: "center", gap: 9,
                    padding: "6px 10px",
                    border: `1px solid ${on ? "var(--xr-hairline-s)" : "transparent"}`,
                    background: on ? "rgba(245,234,213,0.06)" : "transparent",
                    opacity: on ? 1 : 0.42,
                    cursor: "pointer", transition: "150ms",
                    fontFamily: "var(--font-mono, 'JetBrains Mono', monospace)",
                  }}
                >
                  <span style={{
                    width: 9, height: 9, borderRadius: "50%", flexShrink: 0,
                    background: on ? LAYER_PIP[layer] : "transparent",
                    border: on ? "none" : "1.5px solid var(--xr-text-3)",
                    transition: "150ms",
                  }}/>
                  <span style={{ flex: 1, fontSize: 9.5, letterSpacing: "0.06em", color: on ? "var(--xr-text)" : "var(--xr-text-2)" }}>
                    {LAYER_LABEL[layer]}
                  </span>
                  <span style={{ fontSize: 8, letterSpacing: "0.12em", color: "var(--xr-text-3)" }}>
                    {counts[layer] ?? 0}
                  </span>
                  <span style={{
                    width: 24, height: 13, borderRadius: 7, flexShrink: 0,
                    border: `1px solid ${on ? "rgba(232,201,106,0.4)" : "var(--xr-hairline-s)"}`,
                    background: on ? "rgba(232,201,106,0.2)" : "transparent",
                    position: "relative", transition: "200ms", display: "inline-block",
                  }}>
                    <span style={{
                      position: "absolute", top: 2,
                      left: on ? 13 : 2,
                      width: 7, height: 7, borderRadius: "50%",
                      background: on ? "var(--xr-accent)" : "var(--xr-text-3)",
                      transition: "200ms",
                    }}/>
                  </span>
                </button>
              );
            })}
          </div>

          {/* Edges section header */}
          <div style={{
            padding: "9px 14px 7px",
            fontSize: 8, letterSpacing: "0.28em", textTransform: "uppercase",
            color: "var(--xr-text-3)",
            borderBottom: "1px solid var(--xr-hairline)", flexShrink: 0,
          }}>
            Edges
          </div>

          {/* Edge chips + legend — scrollable */}
          <div style={{ flex: 1, overflowY: "auto", padding: "8px 0" }}>
            {EDGE_KINDS.map((kind) => {
              const on = visibleEdges[kind];
              return (
                <button
                  key={kind}
                  type="button"
                  onClick={() => onToggleEdge(kind)}
                  style={{
                    display: "flex", alignItems: "center", gap: 9,
                    padding: "4px 14px", border: "none", background: "none",
                    color: "var(--xr-text)", width: "100%", textAlign: "left",
                    cursor: "pointer",
                    fontFamily: "var(--font-mono, 'JetBrains Mono', monospace)",
                    fontSize: 9, letterSpacing: "0.03em",
                    opacity: on ? 1 : 0.3, transition: "120ms",
                  }}
                >
                  {/* Swatch mirrors the canvas: cool→warm gradient (direction
                      cue) + the universal flow dash. Per-kind color is kept
                      as a faint underlay so kinds are still distinguishable
                      in the legend, but the dominant cue (gradient + dash)
                      matches what the user sees on the graph. */}
                  <svg width="22" height="10" viewBox="0 0 22 10" style={{ flexShrink: 0 }}>
                    <defs>
                      <linearGradient id={`xr-leg-${kind}`} x1="0" y1="0" x2="1" y2="0">
                        <stop offset="0" stopColor="#5ac8fa"/>
                        <stop offset="1" stopColor="#ff9f0a"/>
                      </linearGradient>
                    </defs>
                    <line
                      x1="1" y1="7" x2="21" y2="7"
                      stroke={XR_EDGE_COLOR[kind]}
                      strokeWidth={XR_EDGE_WIDTH[kind]}
                      strokeDasharray={XR_EDGE_DASH[kind]}
                      strokeLinecap="round"
                      opacity={(kind === "attaches" ? 0.7 : 1) * 0.35}
                    />
                    <line
                      x1="1" y1="4" x2="21" y2="4"
                      stroke={`url(#xr-leg-${kind})`}
                      strokeWidth={1.4}
                      strokeDasharray="6 2"
                      strokeLinecap="round"
                    />
                  </svg>
                  <span style={{ flex: 1 }}>{kind}</span>
                  <span style={{ fontSize: 8, color: "var(--xr-text-3)", letterSpacing: "0.12em" }}>
                    {String(edgeCounts[kind] ?? 0).padStart(2, "0")}
                  </span>
                </button>
              );
            })}

            {/* Divider */}
            <div style={{ height: 1, background: "var(--xr-hairline)", margin: "5px 14px" }}/>

            {/* Edge-style legend */}
            <div style={{
              margin: "4px 12px 0",
              padding: "8px 10px",
              border: "1px solid var(--xr-hairline)",
              background: "rgba(13,15,26,0.4)",
            }}>
              <div style={{
                fontSize: 8, letterSpacing: "0.22em", textTransform: "uppercase",
                color: "var(--xr-text-3)", marginBottom: 7,
              }}>
                Edge style
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 5 }}>
                <svg width="28" height="10" viewBox="0 0 28 10">
                  <line x1="1" y1="5" x2="27" y2="5" stroke="#c8c0a0" strokeWidth="1.4" strokeLinecap="round"/>
                </svg>
                <span style={{ fontSize: 8.5, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>same cluster</span>
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 5 }}>
                <svg width="28" height="10" viewBox="0 0 28 10">
                  <line x1="1" y1="5" x2="27" y2="5" stroke="#c8b882" strokeWidth="1.4" strokeDasharray="3 4" strokeLinecap="round"/>
                </svg>
                <span style={{ fontSize: 8.5, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>cross-cluster</span>
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 5, marginTop: 3 }}>
                <svg width="28" height="14" viewBox="0 0 28 14">
                  <circle cx="14" cy="7" r="5" fill="#c4956a" fillOpacity="0.88" stroke="#c4956a" strokeWidth="0.6"/>
                </svg>
                <span style={{ fontSize: 8.5, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>spec</span>
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <svg width="28" height="14" viewBox="0 0 28 14">
                  <circle cx="14" cy="7" r="4.5" fill="#0d0f1a" fillOpacity="0.9" stroke="#7da8bc" strokeWidth="1.5"/>
                  <circle cx="14" cy="7" r="1.5" fill="#7da8bc"/>
                </svg>
                <span style={{ fontSize: 8.5, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>component</span>
              </div>
            </div>

            {/* Divider */}
            <div style={{ height: 1, background: "var(--xr-hairline)", margin: "5px 14px" }}/>

            {/* Status heat-map legend */}
            <div style={{
              margin: "4px 12px 0",
              padding: "8px 10px",
              border: "1px solid var(--xr-hairline)",
              background: "rgba(13,15,26,0.4)",
            }}>
              <div style={{
                fontSize: 8, letterSpacing: "0.22em", textTransform: "uppercase",
                color: "var(--xr-text-3)", marginBottom: 7,
              }}>
                Spec status
              </div>
              {LEGEND_STATUSES.map((status) => (
                <div key={status} style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 4 }}>
                  <svg width="28" height="14" viewBox="0 0 28 14">
                    <circle cx="14" cy="7" r="5" fill={STATUS_FILL[status]} fillOpacity={0.88} stroke={STATUS_FILL[status]} strokeWidth="0.6"/>
                  </svg>
                  <span style={{ fontSize: 8.5, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>
                    {STATUS_LABEL[status]}
                  </span>
                </div>
              ))}

              {/* Readiness chip legend */}
              <div style={{
                fontSize: 8, letterSpacing: "0.22em", textTransform: "uppercase",
                color: "var(--xr-text-3)", marginTop: 8, marginBottom: 5,
              }}>
                Readiness
              </div>
              {(["ready", "pending", "blocked"] as const).map((r) => (
                <div key={r} style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 4 }}>
                  <svg width="28" height="14" viewBox="0 0 28 14">
                    <circle cx="14" cy="7" r="3.5" fill={READINESS_COLOR[r]} stroke="#0d0f1a" strokeWidth="1"/>
                  </svg>
                  <span style={{ fontSize: 8.5, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>
                    {r === "ready" ? "Ready to ship" : r === "pending" ? "Pending rules" : "Blocked"}
                  </span>
                </div>
              ))}
            </div>

            {/* Divider */}
            <div style={{ height: 1, background: "var(--xr-hairline)", margin: "5px 14px" }}/>

            {/* Status-coherence edge warnings toggle */}
            <div style={{ margin: "4px 12px 0" }}>
              <button
                type="button"
                onClick={onToggleCoherenceWarnings}
                style={{
                  display: "flex", alignItems: "center", gap: 9,
                  padding: "6px 10px", width: "100%",
                  border: `1px solid ${showCoherenceWarnings ? "rgba(251,191,36,0.4)" : "var(--xr-hairline)"}`,
                  background: showCoherenceWarnings ? "rgba(251,191,36,0.06)" : "transparent",
                  cursor: "pointer", transition: "150ms",
                  fontFamily: "var(--font-mono, 'JetBrains Mono', monospace)",
                }}
              >
                <span style={{
                  fontSize: 8, letterSpacing: "0.14em", textTransform: "uppercase",
                  color: showCoherenceWarnings ? "#fbbf24" : "var(--xr-text-3)",
                  flex: 1, textAlign: "left", transition: "150ms",
                }}>
                  coherence warnings
                </span>
                <span style={{
                  width: 24, height: 13, borderRadius: 7, flexShrink: 0,
                  border: `1px solid ${showCoherenceWarnings ? "rgba(251,191,36,0.5)" : "var(--xr-hairline-s)"}`,
                  background: showCoherenceWarnings ? "rgba(251,191,36,0.2)" : "transparent",
                  position: "relative", transition: "200ms", display: "inline-block",
                }}>
                  <span style={{
                    position: "absolute", top: 2,
                    left: showCoherenceWarnings ? 13 : 2,
                    width: 7, height: 7, borderRadius: "50%",
                    background: showCoherenceWarnings ? "#fbbf24" : "var(--xr-text-3)",
                    transition: "200ms",
                  }}/>
                </span>
              </button>
              {showCoherenceWarnings && (
                <div style={{
                  padding: "6px 10px 4px",
                  fontFamily: "'JetBrains Mono', monospace",
                }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 4 }}>
                    <svg width="28" height="10" viewBox="0 0 28 10">
                      <line x1="1" y1="5" x2="27" y2="5" stroke="#fbbf24" strokeWidth="1.6" strokeDasharray="6 4" strokeLinecap="round"/>
                    </svg>
                    <span style={{ fontSize: 8, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>amber: suspect</span>
                  </div>
                  <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 2 }}>
                    <svg width="28" height="10" viewBox="0 0 28 10">
                      <line x1="1" y1="5" x2="27" y2="5" stroke="#f87171" strokeWidth="1.6" strokeDasharray="6 4" strokeLinecap="round"/>
                    </svg>
                    <span style={{ fontSize: 8, letterSpacing: "0.04em", color: "var(--xr-text-2)" }}>red: incoherent</span>
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>
      </div>
    </aside>
  );
}
