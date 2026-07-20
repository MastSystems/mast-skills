import { domainColor } from "@/lib/domainColors";
import { XR_EDGE_COLOR } from "@/lib/edgeKinds";
import { STATUS_FILL, STATUS_LABEL, READINESS_COLOR } from "@/lib/statusColors";
import type { EdgeKind, Status, Readiness } from "@/domain";

export interface InspectorData {
  id: string;
  kind: "spec" | "component";
  title: string;
  domain: string;
  mass: number;
  edgeCount: number;
  touchingKinds: ReadonlySet<EdgeKind>;
  status?: Status;
  readiness?: Readiness;
  blockerCount?: number;
}

export function NodeInspector({ node }: { node: InspectorData | null }) {
  const color = domainColor(node?.domain);
  const domainLabel = node
    ? node.domain.charAt(0).toUpperCase() + node.domain.slice(1)
    : "";

  return (
    <div
      style={{
        position: "fixed",
        left: 218,
        bottom: 46,
        width: 288,
        zIndex: 25,
        background: "rgba(13,15,26,0.93)",
        backdropFilter: "blur(14px)",
        border: "1px solid var(--xr-hairline-s)",
        opacity: node ? 1 : 0,
        transform: node ? "translateY(0)" : "translateY(6px)",
        transition: "220ms ease",
        pointerEvents: "none",
      }}
    >
      {node && (
        <>
          {/* Header */}
          <div style={{ padding: "12px 16px 10px", borderBottom: "1px solid var(--xr-hairline)" }}>
            <div style={{
              fontSize: 8, letterSpacing: "0.26em", color: "var(--xr-text-2)",
              textTransform: "uppercase", marginBottom: 4,
              fontFamily: "'JetBrains Mono', monospace",
            }}>
              {node.kind === "spec" ? "Specification · L7" : "Component · L6"}
            </div>
            <div style={{
              fontFamily: "Fraunces, 'Iowan Old Style', Georgia, serif",
              fontSize: 16, fontWeight: 300, letterSpacing: "0.01em",
              color: "var(--xr-text)", lineHeight: 1.2, marginBottom: 3,
            }}>
              {node.title}
            </div>
            <div style={{
              fontFamily: "'JetBrains Mono', monospace",
              fontSize: 9, color: "var(--xr-accent)", letterSpacing: "0.08em",
            }}>
              {node.id}
            </div>
          </div>

          {/* Body rows */}
          <div style={{ padding: "8px 0" }}>
            {/* Status (specs only) */}
            {node.kind === "spec" && node.status && (
              <div style={{
                display: "grid", gridTemplateColumns: "72px 1fr",
                gap: 10, padding: "5px 16px",
                fontFamily: "'JetBrains Mono', monospace",
              }}>
                <div style={{ fontSize: 8, letterSpacing: "0.18em", textTransform: "uppercase", color: "var(--xr-text-2)", paddingTop: 1 }}>
                  Status
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <span style={{
                    display: "inline-block", width: 7, height: 7, borderRadius: "50%",
                    background: STATUS_FILL[node.status],
                  }}/>
                  <span style={{ fontFamily: "Fraunces, Georgia, serif", color: "var(--xr-text)", fontSize: 11 }}>
                    {STATUS_LABEL[node.status]}
                  </span>
                  {node.readiness && (
                    <span style={{
                      fontFamily: "'JetBrains Mono', monospace",
                      fontSize: 7.5, letterSpacing: "0.1em",
                      padding: "1px 5px",
                      border: `1px solid ${READINESS_COLOR[node.readiness]}55`,
                      color: READINESS_COLOR[node.readiness],
                      marginLeft: 4,
                    }}>
                      {node.readiness === "ready" ? "READY" : node.readiness === "pending" ? "PENDING" : "BLOCKED"}
                    </span>
                  )}
                </div>
              </div>
            )}

            {/* Blocker count (specs only) */}
            {node.kind === "spec" && node.blockerCount != null && node.blockerCount > 0 && (
              <div style={{
                display: "grid", gridTemplateColumns: "72px 1fr",
                gap: 10, padding: "5px 16px",
                fontFamily: "'JetBrains Mono', monospace",
              }}>
                <div style={{ fontSize: 8, letterSpacing: "0.18em", textTransform: "uppercase", color: "var(--xr-text-2)", paddingTop: 1 }}>
                  Blockers
                </div>
                <div style={{ fontFamily: "Fraunces, Georgia, serif", color: "#f87171", fontSize: 11 }}>
                  {node.blockerCount} blocking {node.blockerCount === 1 ? "spec" : "specs"}
                </div>
              </div>
            )}

            {/* Domain */}
            <div style={{
              display: "grid", gridTemplateColumns: "72px 1fr",
              gap: 10, padding: "5px 16px",
              fontFamily: "'JetBrains Mono', monospace",
            }}>
              <div style={{ fontSize: 8, letterSpacing: "0.18em", textTransform: "uppercase", color: "var(--xr-text-2)", paddingTop: 1 }}>
                Domain
              </div>
              <div style={{ fontFamily: "Fraunces, Georgia, serif", color: "var(--xr-text)", fontSize: 11 }}>
                <span style={{ color }}>{domainLabel}</span>{" "}
                <em style={{ fontStyle: "italic", color: "var(--xr-text-2)", fontSize: 10 }}>dominant</em>
              </div>
            </div>

            {/* Relations */}
            {node.touchingKinds.size > 0 && (
              <div style={{
                display: "grid", gridTemplateColumns: "72px 1fr",
                gap: 10, padding: "5px 16px",
                fontFamily: "'JetBrains Mono', monospace",
              }}>
                <div style={{ fontSize: 8, letterSpacing: "0.18em", textTransform: "uppercase", color: "var(--xr-text-2)", paddingTop: 1 }}>
                  Relations
                </div>
                <div style={{ display: "flex", gap: 4, flexWrap: "wrap", marginTop: 1 }}>
                  {Array.from(node.touchingKinds).map((k) => (
                    <span
                      key={k}
                      style={{
                        fontFamily: "'JetBrains Mono', monospace",
                        fontSize: 8, letterSpacing: "0.1em",
                        padding: "1.5px 5px",
                        border: `1px solid ${XR_EDGE_COLOR[k]}55`,
                        color: XR_EDGE_COLOR[k],
                        opacity: 0.8,
                      }}
                    >
                      {k}
                    </span>
                  ))}
                </div>
              </div>
            )}

            {/* Weight */}
            <div style={{
              display: "grid", gridTemplateColumns: "72px 1fr",
              gap: 10, padding: "5px 16px",
              fontFamily: "'JetBrains Mono', monospace",
            }}>
              <div style={{ fontSize: 8, letterSpacing: "0.18em", textTransform: "uppercase", color: "var(--xr-text-2)", paddingTop: 1 }}>
                Weight
              </div>
              <div style={{ fontFamily: "Fraunces, Georgia, serif", color: "var(--xr-text)", fontSize: 11 }}>
                <em style={{ fontStyle: "italic", color: "var(--xr-text-2)", fontSize: 10 }}>
                  mass {node.mass.toFixed(2)} · {node.edgeCount} edges
                </em>
              </div>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
