import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useXRayGraph } from "@/services/xray";
import { inspectorId, escapeAction } from "@/lib/xrayInteraction";

// Module-scoped so the snapshot survives XRay unmount/remount cycles
// (e.g. navigating to /spec/$id and back). useRef would die with the
// component, causing the d3 sim to re-seed from the dagre LR layout and
// look "scattered" until alpha decayed.
const persistedPositions = new Map<string, { x: number; y: number }>();
import { startXRayLayout } from "@/lib/xrayLayout";
import { DEFAULT_VISIBLE_EDGES, EDGE_KINDS } from "@/lib/edgeKinds";
import { EDGE_WEIGHTS } from "@/lib/pagerank";
import { collapseEdges } from "@/lib/collapseEdges";
import { computeDominantDomain } from "@/lib/dominantDomain";
import { LayerSlicer } from "@/components/xray/LayerSlicer";
import { NodeInspector, type InspectorData } from "@/components/xray/NodeInspector";
import { XRaySvgCanvas } from "@/components/xray/XRaySvgCanvas";
import type { PresetId, XRayPreset } from "@/lib/presets";
import type { EdgeKind, Status, Readiness } from "@/domain";
import { parseStatus } from "@/domain";

const reducedMotion =
  typeof window !== "undefined" &&
  window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;

// Full rotation every 4 minutes (degrees per ms).
const ROTATION_SPEED = 360 / (4 * 60 * 1000);

export function XRay() {
  const { data, error, isLoading } = useXRayGraph();
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const [visible, setVisible] = useState<Record<string, boolean>>({ L7: true, L6: true });
  const [visibleEdges, setVisibleEdges] = useState<Record<EdgeKind, boolean>>(
    { ...DEFAULT_VISIBLE_EDGES },
  );
  const [activePreset, setActivePreset] = useState<PresetId | null>(null);
  const [sameDomainOnly, setSameDomainOnly] = useState(() => {
    if (typeof window === "undefined") return false;
    try {
      return window.sessionStorage.getItem("xray.sameDomainOnly") === "true";
    } catch {
      return false;
    }
  });

  const applyPreset = useCallback((preset: XRayPreset) => {
    const edgeRecord = {} as Record<EdgeKind, boolean>;
    for (const k of EDGE_KINDS) edgeRecord[k] = preset.edges.has(k);
    setVisibleEdges(edgeRecord);
    setVisible({ L6: preset.layers.L6, L7: preset.layers.L7 });
    setActivePreset(preset.id);
  }, []);

  const [positions, setPositions] = useState<Map<string, { x: number; y: number }>>(
    () => new Map(persistedPositions),
  );

  // Rotation angle lives here so its setState batches with setPositions in a single RAF.
  const [angle, setAngle] = useState(0);
  const angleRef = useRef(0);
  const hoveredRef = useRef(hoveredId);
  useEffect(() => { hoveredRef.current = hoveredId; }, [hoveredId]);
  const focusedRef = useRef(focusedId);
  useEffect(() => { focusedRef.current = focusedId; }, [focusedId]);

  const [showCoherenceWarnings, setShowCoherenceWarnings] = useState(false);

  const specs = data?.specs ?? [];
  const components = data?.components ?? [];
  const edges = data?.edges ?? [];

  // ── Analytics maps for status heat-map, PR-ready chip, blocked-by chain ──
  const specStatusMap = useMemo(() => {
    const m = new Map<string, Status>();
    for (const s of specs) m.set(s.id, parseStatus(s.status));
    return m;
  }, [specs]);

  const specReadinessMap = useMemo(() => {
    const m = new Map<string, Readiness>();
    for (const s of specs) m.set(s.id, s.readiness);
    return m;
  }, [specs]);

  const specBlockedByMap = useMemo(() => {
    const m = new Map<string, ReadonlyArray<string>>();
    for (const s of specs) {
      if (s.blockedByIds.length > 0) m.set(s.id, s.blockedByIds);
    }
    return m;
  }, [specs]);

  useEffect(() => {
    function onKey(ev: KeyboardEvent) {
      if (ev.key !== "Escape") return;
      const action = escapeAction(hoveredRef.current, focusedRef.current);
      if (action === "clear-focus") setFocusedId(null);
      else if (action === "clear-hover") setHoveredId(null);
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const specIds = useMemo(() => specs.map((s) => s.id), [specs]);
  const componentIds = useMemo(() => components.map((c) => c.id), [components]);

  const componentDomain = useMemo(() => {
    const m = new Map<string, string>();
    for (const c of components) m.set(c.id, c.domain);
    return m;
  }, [components]);

  const specAttachedDomains = useMemo(() => {
    const m = new Map<string, string[]>();
    for (const e of edges) {
      if (e.kind !== "attaches") continue;
      const dom = componentDomain.get(e.to);
      if (!dom) continue;
      const arr = m.get(e.from) ?? [];
      if (!arr.includes(dom)) arr.push(dom);
      m.set(e.from, arr);
    }
    return m;
  }, [edges, componentDomain]);

  const dominantDomain = useMemo(
    () =>
      computeDominantDomain({
        specs: specs.map((s) => ({ id: s.id, attached: specAttachedDomains.get(s.id) ?? [] })),
        components: components.map((c) => ({ id: c.id, domain: c.domain })),
        edges,
      }),
    [specs, components, edges, specAttachedDomains],
  );

  const activeKinds = useMemo(() => {
    const s = new Set<EdgeKind>();
    for (const k of Object.keys(visibleEdges) as EdgeKind[]) {
      if (visibleEdges[k]) s.add(k);
    }
    return s;
  }, [visibleEdges]);

  useEffect(() => {
    if (specIds.length + componentIds.length === 0) return;

    const handle = startXRayLayout({
      specIds, componentIds, edges,
      componentDomain, specAttachedDomains,
      dominantDomain, activeKinds,
      sameDomainOnly,
    });

    // Restore previous positions for graceful re-settle on edge-kind toggles
    // and across XRay unmount/remount (navigate to detail and back).
    // d3 reads node x/y before the first tick, so overriding here avoids the dagre-seed jump.
    if (persistedPositions.size > 0) {
      let allKnown = true;
      for (const node of handle.nodes) {
        if (node.layer === "L0") continue;
        const prev = persistedPositions.get(node.id);
        if (prev) { node.x = prev.x; node.y = prev.y; }
        else allKnown = false;
      }
      // Only use gentle alpha when the node set is unchanged (pure edge-toggle transition).
      if (allKnown) handle.sim.alpha(0.015);
    }

    if (reducedMotion) {
      handle.stop();
      for (let i = 0; i < 300; i++) handle.sim.tick();
      const snap = new Map<string, { x: number; y: number }>();
      for (const n of handle.nodes) {
        if (n.layer !== "L0") snap.set(n.id, { x: n.x ?? 0, y: n.y ?? 0 });
      }
      setPositions(snap);
      setAngle(0);
      return () => {
        persistedPositions.clear();
        for (const n of handle.nodes) {
          if (n.layer !== "L0") persistedPositions.set(n.id, { x: n.x ?? 0, y: n.y ?? 0 });
        }
        handle.stop();
      };
    }

    let rafId = 0;
    let lastTime: number | null = null;
    const pump = (time: number) => {
      // Advance rotation angle (paused while hovering or focused on a node).
      if (lastTime !== null && !hoveredRef.current && !focusedRef.current) {
        const delta = time - lastTime;
        angleRef.current = (angleRef.current + ROTATION_SPEED * delta) % 360;
      }
      lastTime = time;

      // Only rebuild positions while the sim is still settling — once alpha drops
      // below alphaMin the node coordinates are stable and rebuilding is wasted work.
      if (handle.sim.alpha() > handle.sim.alphaMin()) {
        const next = new Map<string, { x: number; y: number }>();
        for (const n of handle.nodes) {
          if (n.layer !== "L0") next.set(n.id, { x: n.x ?? 0, y: n.y ?? 0 });
        }
        setPositions(next);
      }

      // setAngle + setPositions in the same callback batch into one render under React 18.
      setAngle(angleRef.current);
      rafId = requestAnimationFrame(pump);
    };
    rafId = requestAnimationFrame(pump);

    return () => {
      // Save positions before teardown so the next mount (whether from
      // edge-kind toggle or detail-page navigation) can restore them.
      persistedPositions.clear();
      for (const n of handle.nodes) {
        if (n.layer !== "L0") persistedPositions.set(n.id, { x: n.x ?? 0, y: n.y ?? 0 });
      }
      handle.stop();
      cancelAnimationFrame(rafId);
    };
  }, [specIds, componentIds, edges, componentDomain, specAttachedDomains, dominantDomain, activeKinds, sameDomainOnly]);

  const mass = useMemo(() => {
    const m = new Map<string, number>();
    for (const e of edges) {
      const w = EDGE_WEIGHTS[e.kind] ?? 0.3;
      m.set(e.from, (m.get(e.from) ?? 0) + w);
      m.set(e.to,   (m.get(e.to)   ?? 0) + w);
    }
    return m;
  }, [edges]);

  const compositeEdges = useMemo(
    () => collapseEdges(edges, activeKinds),
    [edges, activeKinds],
  );

  const visibleCompositeEdges = useMemo(() => {
    if (!sameDomainOnly) return compositeEdges;
    return compositeEdges.filter((e) => {
      const fd = dominantDomain.get(e.from);
      const td = dominantDomain.get(e.to);
      return fd && td && fd === td;
    });
  }, [compositeEdges, sameDomainOnly, dominantDomain]);

  const edgeCounts = useMemo(() => {
    const base: Record<EdgeKind, number> = {
      DependsOn: 0, Extends: 0, Cites: 0, References: 0,
      Targets: 0, attaches: 0, Connects: 0,
    };
    for (const e of edges) base[e.kind] += 1;
    return base;
  }, [edges]);

  const inspectorNode = useMemo((): InspectorData | null => {
    // Hover wins so the inspector can scan neighbors while focus anchors
    // the zoom/dim. Falls back to focusedId so the focused node's card
    // shows when nothing is hovered.
    const id = inspectorId(hoveredId, focusedId);
    if (!id) return null;
    const isSpec = specs.some((s) => s.id === id);
    const isComp = components.some((c) => c.id === id);
    if (!isSpec && !isComp) return null;

    const touchingKinds = new Set<EdgeKind>();
    for (const e of edges) {
      if (e.from === id || e.to === id) touchingKinds.add(e.kind);
    }

    const domain = isSpec
      ? (dominantDomain.get(id) ?? "")
      : (componentDomain.get(id) ?? "");

    const specNode = isSpec ? specs.find((s) => s.id === id) : undefined;

    return {
      id,
      kind: isSpec ? "spec" : "component",
      title: id.replace(/-/g, " "),
      domain,
      mass: mass.get(id) ?? 0,
      edgeCount: edges.filter((e) => e.from === id || e.to === id).length,
      touchingKinds,
      status: specNode ? specStatusMap.get(id) : undefined,
      readiness: specNode ? specReadinessMap.get(id) : undefined,
      blockerCount: specNode ? (specNode.blockedByIds.length) : undefined,
    };
  }, [focusedId, hoveredId, specs, components, edges, dominantDomain, componentDomain, mass, specStatusMap, specReadinessMap]);

  const counts: Record<string, number> = { L7: specs.length, L6: components.length };

  return (
    <div style={{ display: "flex", height: "100%", background: "var(--xr-bg)" }}>
      <LayerSlicer
        visible={visible}
        counts={counts}
        onToggle={(layer) => {
          setActivePreset(null);
          setVisible((v) => ({ ...v, [layer]: !v[layer] }));
        }}
        visibleEdges={visibleEdges}
        edgeCounts={edgeCounts}
        onToggleEdge={(kind) => {
          setActivePreset(null);
          setVisibleEdges((v) => ({ ...v, [kind]: !v[kind] }));
        }}
        sameDomainOnly={sameDomainOnly}
        onToggleSameDomainOnly={() => {
          setSameDomainOnly((v) => {
            const next = !v;
            try {
              window.sessionStorage.setItem("xray.sameDomainOnly", String(next));
            } catch {
              /* storage may be unavailable (private mode, quota, SSR) */
            }
            return next;
          });
        }}
        activePreset={activePreset}
        onPreset={applyPreset}
        showCoherenceWarnings={showCoherenceWarnings}
        onToggleCoherenceWarnings={() => setShowCoherenceWarnings((v) => !v)}
      />

      <div style={{ position: "relative", flex: 1 }}>
        {isLoading && (
          <div style={{
            position: "absolute", inset: 0, zIndex: 10,
            display: "flex", alignItems: "center", justifyContent: "center",
            color: "var(--xr-text-2)",
            fontFamily: "'JetBrains Mono', monospace", fontSize: 11,
          }}>
            loading corpus…
          </div>
        )}
        {error && (
          <div style={{
            position: "absolute", inset: 0, zIndex: 10,
            display: "flex", flexDirection: "column", alignItems: "center",
            justifyContent: "center", gap: 8, color: "var(--xr-text-2)",
            fontFamily: "'JetBrains Mono', monospace", fontSize: 11,
          }}>
            <p>failed to load corpus</p>
            <p style={{ fontSize: 10 }}>{error.message}</p>
          </div>
        )}
        <XRaySvgCanvas
          specs={specs}
          components={components}
          compositeEdges={visibleCompositeEdges}
          positions={positions}
          dominantDomain={dominantDomain}
          componentDomain={componentDomain}
          mass={mass}
          visible={visible}
          hoveredId={hoveredId}
          onHover={setHoveredId}
          focusedId={focusedId}
          onFocus={setFocusedId}
          angle={angle}
          specStatusMap={specStatusMap}
          specReadinessMap={specReadinessMap}
          specBlockedByMap={specBlockedByMap}
          showCoherenceWarnings={showCoherenceWarnings}
        />
        <NodeInspector node={inspectorNode} />
      </div>
    </div>
  );
}

export { EDGE_KINDS };
