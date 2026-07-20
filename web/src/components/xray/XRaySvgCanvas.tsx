import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { domainColor } from "@/lib/domainColors";
import {
  computeStalkAnchors,
  bundledEdgePath,
  straightBowPath,
} from "@/lib/edgeBundling";
import {
  dimId as selectDimId,
  nodeClickAction,
  isDragClick,
} from "@/lib/xrayInteraction";
import { STATUS_FILL, READINESS_COLOR } from "@/lib/statusColors";
import { edgeCoherence, COHERENCE_STROKE } from "@/lib/statusCoherence";
import type { CompositeEdge } from "@/lib/collapseEdges";
import type { ComponentKind, Readiness, Status } from "@/domain";
import { ComponentKindGlyph } from "@/lib/componentGlyphs";

// Y-axis squash factor: sin(~25°) ≈ 0.42 — disc viewed at 25° from overhead
const TILT = 0.42;

// Focus zoom multiplier on top of the current pan/zoom level. Capped at
// the wheel-zoom max (2.5) so the focused node is always large but never
// blown past usable scale.
const FOCUS_ZOOM = 2.5;
const FOCUS_DURATION_MS = 400;

export interface XRaySvgCanvasProps {
  specs: ReadonlyArray<{ id: string; title: string; status: string }>;
  components: ReadonlyArray<{ id: string; name: string; domain: string; componentKind: ComponentKind }>;
  compositeEdges: ReadonlyArray<CompositeEdge>;
  positions: ReadonlyMap<string, { x: number; y: number }>;
  dominantDomain: ReadonlyMap<string, string>;
  componentDomain: ReadonlyMap<string, string>;
  mass: ReadonlyMap<string, number>;
  visible: Record<string, boolean>;
  onHover: (id: string | null) => void;
  hoveredId: string | null;
  focusedId: string | null;
  onFocus: (id: string | null) => void;
  angle: number;
  /** Spec ID -> lifecycle status (for status heat-map on L7 nodes). */
  specStatusMap: ReadonlyMap<string, Status>;
  /** Spec ID -> readiness signal (for PR-ready chip). */
  specReadinessMap: ReadonlyMap<string, Readiness>;
  /** Spec ID -> list of blocker spec IDs (for blocked-by chain highlight). */
  specBlockedByMap: ReadonlyMap<string, ReadonlyArray<string>>;
  /** Whether to show status-coherence edge warnings. */
  showCoherenceWarnings: boolean;
}

function orbRadius(mass: number): number {
  return 4 + Math.min(Math.sqrt(mass) * 3.2, 16);
}

interface DomainGroup {
  id: string;
  color: string;
  label: string;
  members: Array<{ id: string; x: number; y: number }>;
}

export function XRaySvgCanvas({
  specs,
  components,
  compositeEdges,
  positions,
  dominantDomain,
  componentDomain,
  mass,
  visible,
  onHover,
  hoveredId,
  focusedId,
  onFocus,
  angle,
  specStatusMap,
  specReadinessMap,
  specBlockedByMap,
  showCoherenceWarnings,
}: XRaySvgCanvasProps) {
  const navigate = useNavigate();
  const svgRef = useRef<SVGSVGElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{ sx: number; sy: number; tx: number; ty: number } | null>(null);
  const [transform, setTransform] = useState({ x: 0, y: 0, k: 1 });
  const transformRef = useRef(transform);
  useEffect(() => { transformRef.current = transform; }, [transform]);

  // ── Blocked-by chain: BFS walk from hovered/focused spec ──
  const blockerChain = useMemo(() => {
    const activeId = hoveredId ?? focusedId;
    if (!activeId) return new Set<string>();
    const blockers = specBlockedByMap.get(activeId);
    if (!blockers || blockers.length === 0) return new Set<string>();

    // BFS to find transitive blocker chain
    const visited = new Set<string>();
    const queue = [...blockers];
    while (queue.length > 0) {
      const id = queue.shift()!;
      if (visited.has(id)) continue;
      visited.add(id);
      const next = specBlockedByMap.get(id);
      if (next) {
        for (const n of next) {
          if (!visited.has(n)) queue.push(n);
        }
      }
    }
    return visited;
  }, [hoveredId, focusedId, specBlockedByMap]);

  // Snapshot of the user's pan/zoom right before they focused a node, so
  // pressing Escape (or clicking the background) restores the prior view.
  const preFocusTransformRef = useRef<{ x: number; y: number; k: number } | null>(null);

  // Which domain (if any) the cursor is currently over -- halo OR a node
  // belonging to that domain. Cleared via a microtask (queueMicrotask, not
  // setTimeout) so leaving the halo and entering a node in the same domain
  // reads as continuous hover. Microtasks run before the next paint, so the
  // cleared state never has a chance to render -- zero flicker.
  const [activeDomain, setActiveDomain] = useState<string | null>(null);
  const clearScheduledRef = useRef(false);
  const enterDomain = useCallback((id: string | undefined) => {
    if (!id) return;
    clearScheduledRef.current = false;
    setActiveDomain(id);
  }, []);
  const leaveDomain = useCallback(() => {
    clearScheduledRef.current = true;
    queueMicrotask(() => {
      if (!clearScheduledRef.current) return;
      clearScheduledRef.current = false;
      setActiveDomain(null);
    });
  }, []);

  // Orthographic projection: rotate around the live cluster centroid, then squash Y.
  // Subtracting the centroid before rotating keeps the cluster spinning around its own
  // center of mass rather than the SVG origin (which the d3 radial leash only weakly enforces).
  const [centroidX, centroidY] = (() => {
    if (positions.size === 0) return [0, 0] as const;
    let sx = 0, sy = 0;
    for (const p of positions.values()) { sx += p.x; sy += p.y; }
    return [sx / positions.size, sy / positions.size] as const;
  })();

  const rad = angle * Math.PI / 180;
  const cosA = Math.cos(rad);
  const sinA = Math.sin(rad);
  const getVPos = (x: number, y: number) => {
    const dx = x - centroidX;
    const dy = y - centroidY;
    return {
      x: dx * cosA - dy * sinA,
      y: (dx * sinA + dy * cosA) * TILT,
    };
  };

  // Auto-fit once when positions first arrive.
  // getVPos centres on the cluster centroid, so the rotation origin is always (0,0) in
  // inner SVG space. The outer translate just needs to point (0,0) at the viewport centre;
  // scale is derived from the extent of raw positions relative to their centroid.
  const fittedRef = useRef(false);
  useEffect(() => {
    if (fittedRef.current || positions.size === 0) return;
    const el = containerRef.current;
    if (!el) return;
    let sx = 0, sy = 0;
    for (const p of positions.values()) { sx += p.x; sy += p.y; }
    const cx = sx / positions.size;
    const cy = sy / positions.size;
    let maxDist = 0;
    for (const p of positions.values()) {
      maxDist = Math.max(maxDist, Math.hypot(p.x - cx, p.y - cy));
    }
    if (maxDist === 0) return;
    const pad = 80;
    const k = Math.min(
      (el.clientWidth  / 2 - pad) / maxDist,
      (el.clientHeight / 2 - pad) / (maxDist * TILT),
      1,
    );
    setTransform({ x: el.clientWidth / 2, y: el.clientHeight / 2, k });
    fittedRef.current = true;
  }, [positions]);

  // Wheel zoom (zoom toward cursor) — on the container div so it fires over nodes too
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const factor = e.deltaY < 0 ? 1.1 : 1 / 1.1;
      setTransform((prev) => {
        const k = Math.max(0.2, Math.min(2.5, prev.k * factor));
        const ratio = k / prev.k;
        return { x: mx - (mx - prev.x) * ratio, y: my - (my - prev.y) * ratio, k };
      });
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  // Drag-to-pan: window-level listeners so drag survives moving over nodes.
  // Tracks whether the most recent pointer interaction on the background
  // turned into an actual drag, so the trailing `click` event (which fires
  // even after a drag) can be suppressed instead of exiting focus.
  const dragMovedRef = useRef(false);

  const onBgPointerDown = useCallback((e: React.PointerEvent) => {
    const t = transformRef.current;
    dragRef.current = { sx: e.clientX, sy: e.clientY, tx: t.x, ty: t.y };
    dragMovedRef.current = false;
    const onMove = (ev: PointerEvent) => {
      const d = dragRef.current;
      if (!d) return;
      if (isDragClick(d.sx, d.sy, ev.clientX, ev.clientY)) {
        dragMovedRef.current = true;
      }
      setTransform((prev) => ({ ...prev, x: d.tx + (ev.clientX - d.sx), y: d.ty + (ev.clientY - d.sy) }));
    };
    const onUp = () => {
      dragRef.current = null;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }, []);

  const onBgClick = useCallback(() => {
    // Browser fires `click` after a drag's `pointerup`; ignore that case
    // so panning the canvas while focused doesn't kick the user out.
    if (dragMovedRef.current) {
      dragMovedRef.current = false;
      return;
    }
    if (focusedId) onFocus(null);
    else onHover(null);
  }, [focusedId, onFocus, onHover]);

  // Animate transform on focus changes. On focus, snapshot the pre-focus
  // transform and pan+zoom to center the node. On unfocus, restore the
  // snapshot. While focused, rotation pauses (see XRay.tsx focusedRef).
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    let target: { x: number; y: number; k: number } | null = null;
    if (focusedId == null) {
      const pre = preFocusTransformRef.current;
      preFocusTransformRef.current = null;
      if (!pre) return;
      target = pre;
    } else {
      const raw = positions.get(focusedId);
      if (!raw) return;
      if (!preFocusTransformRef.current) {
        preFocusTransformRef.current = { ...transformRef.current };
      }
      const vp = getVPos(raw.x, raw.y);
      const k = Math.min(FOCUS_ZOOM, 2.5);
      target = {
        x: el.clientWidth / 2 - k * vp.x,
        y: el.clientHeight / 2 - k * vp.y,
        k,
      };
    }

    const from = { ...transformRef.current };
    const start = performance.now();
    let raf = 0;
    const tick = (now: number) => {
      const elapsed = now - start;
      const t = Math.min(elapsed / FOCUS_DURATION_MS, 1);
      const e = 1 - Math.pow(1 - t, 3);
      setTransform({
        x: from.x + (target!.x - from.x) * e,
        y: from.y + (target!.y - from.y) * e,
        k: from.k + (target!.k - from.k) * e,
      });
      if (t < 1) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
    // getVPos depends on angle but we deliberately capture the node position
    // at the moment focusedId changes — chasing a rotating target would jitter.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focusedId]);

  // Build domain groups using visual (projected) positions so halos track the rotation.
  const domainGroups = (() => {
    const groups = new Map<string, DomainGroup>();
    for (const c of components) {
      if (!visible.L6) continue;
      const pos = positions.get(c.id);
      if (!pos) continue;
      const vp = getVPos(pos.x, pos.y);
      const dom = c.domain;
      if (!groups.has(dom)) {
        groups.set(dom, {
          id: dom,
          color: domainColor(dom),
          label: dom.charAt(0).toUpperCase() + dom.slice(1),
          members: [],
        });
      }
      groups.get(dom)!.members.push({ id: c.id, x: vp.x, y: vp.y });
    }
    for (const s of specs) {
      if (!visible.L7) continue;
      const pos = positions.get(s.id);
      if (!pos) continue;
      const vp = getVPos(pos.x, pos.y);
      const dom = dominantDomain.get(s.id);
      if (!dom) continue;
      if (!groups.has(dom)) {
        groups.set(dom, {
          id: dom,
          color: domainColor(dom),
          label: dom.charAt(0).toUpperCase() + dom.slice(1),
          members: [],
        });
      }
      groups.get(dom)!.members.push({ id: s.id, x: vp.x, y: vp.y });
    }
    return Array.from(groups.values());
  })();

  const specIdSet = useMemo(() => new Set(specs.map((s) => s.id)), [specs]);
  const compIdSet = useMemo(() => new Set(components.map((c) => c.id)), [components]);

  // Per-source stalk anchors in RAW position space — projected via getVPos at render.
  // Recomputed each render: cheap (~hundreds of ops), rotates naturally with the cluster.
  const stalkAnchors = computeStalkAnchors(positions, compositeEdges);

  // Pre-compute per-edge render data in one pass so gradients can live in
  // <defs> (canonical paint-server location, friendlier to non-browser SVG
  // consumers) while paths render in the body. dimKey/touching depend on
  // hover + focus state so this is inherently per-render — no useMemo gain.
  const dimKey = selectDimId(hoveredId, focusedId);
  const renderableEdges = compositeEdges.flatMap((e) => {
    const aRaw = positions.get(e.from);
    const bRaw = positions.get(e.to);
    if (!aRaw || !bRaw) return [];
    const fromVisible =
      (visible.L7 && specIdSet.has(e.from)) ||
      (visible.L6 && compIdSet.has(e.from));
    const toVisible =
      (visible.L7 && specIdSet.has(e.to)) ||
      (visible.L6 && compIdSet.has(e.to));
    if (!fromVisible || !toVisible) return [];

    const aPos = getVPos(aRaw.x, aRaw.y);
    const bPos = getVPos(bRaw.x, bRaw.y);

    const fromDom = dominantDomain.get(e.from);
    const toDom = dominantDomain.get(e.to);
    const isCross = fromDom !== undefined && toDom !== undefined && fromDom !== toDom;
    const baseOpacity = isCross
      ? Math.min(0.24 + 0.08 * e.weight, 0.55)
      : Math.min(0.42 + 0.12 * e.weight, 0.88);
    const baseWidth = Math.max(0.5 + e.weight * 1.0, 0.85);

    const touching = dimKey !== null && (e.from === dimKey || e.to === dimKey);

    // Blocked-by chain: highlight edges between the hovered node and its blockers
    const inBlockerChain = blockerChain.size > 0 && (
      (blockerChain.has(e.from) && blockerChain.has(e.to)) ||
      (blockerChain.has(e.from) && (e.to === (hoveredId ?? focusedId))) ||
      (blockerChain.has(e.to) && (e.from === (hoveredId ?? focusedId)))
    );

    const opacity = dimKey !== null ? (touching ? 0.96 : 0.05) : baseOpacity;
    const strokeWidth = touching ? baseWidth * 1.7 : baseWidth;

    // Status-coherence edge warning: override stroke color for incoherent edges
    let coherenceOverride: string | null = null;
    if (showCoherenceWarnings) {
      // Check all constituent edge kinds for coherence issues
      for (const kind of e.kinds) {
        const fromStatus = specStatusMap.get(e.from);
        const toStatus = specStatusMap.get(e.to);
        if (fromStatus && toStatus) {
          const level = edgeCoherence(kind, fromStatus, toStatus);
          if (level === "red") { coherenceOverride = COHERENCE_STROKE.red; break; }
          if (level === "amber" && !coherenceOverride) coherenceOverride = COHERENCE_STROKE.amber;
        }
      }
    }

    const anchorRaw = stalkAnchors.get(e.from);
    const d = anchorRaw
      ? bundledEdgePath(aPos, bPos, getVPos(anchorRaw.x, anchorRaw.y))
      : straightBowPath(aPos, bPos);

    const gradId = `xr-dir-${e.from}-${e.to}`;
    return [{ key: `${e.from}|${e.to}`, gradId, aPos, bPos, d, opacity, strokeWidth, coherenceOverride, inBlockerChain }];
  });

  return (
    <div
      ref={containerRef}
      style={{
        position: "absolute", inset: 0,
        background: `
          repeating-linear-gradient(0deg,   transparent, transparent 23px, var(--xr-grid) 24px),
          repeating-linear-gradient(90deg,  transparent, transparent 23px, var(--xr-grid) 24px),
          var(--xr-bg)
        `,
        overflow: "hidden",
      }}
    >
      <svg
        ref={svgRef}
        width="100%" height="100%"
        style={{ display: "block" }}
      >
        <defs>
          <filter id="xr-halo-blur" x="-60%" y="-60%" width="220%" height="220%">
            <feGaussianBlur stdDeviation="22"/>
          </filter>
          <filter id="xr-soft-glow" x="-60%" y="-60%" width="220%" height="220%">
            <feGaussianBlur stdDeviation="3.5"/>
          </filter>
          {/* Per-edge direction gradients (cool source → warm target). Live
              here in <defs> per SVG convention; userSpaceOnUse means the
              endpoints are interpreted in the use-site's coordinate system,
              i.e. the same scaled/translated space as the referencing path. */}
          {renderableEdges.map((p) => (
            <linearGradient
              key={p.gradId}
              id={p.gradId}
              gradientUnits="userSpaceOnUse"
              x1={p.aPos.x} y1={p.aPos.y} x2={p.bPos.x} y2={p.bPos.y}
            >
              <stop offset="0" stopColor="#5ac8fa"/>
              <stop offset="1" stopColor="#ff9f0a"/>
            </linearGradient>
          ))}
        </defs>

        {/* Background rect — captures pan + pane-click */}
        <rect
          x="0" y="0" width="100%" height="100%"
          fill="transparent"
          style={{ cursor: "grab" }}
          onPointerDown={onBgPointerDown}
          onClick={onBgClick}
        />

        <g transform={`translate(${transform.x},${transform.y}) scale(${transform.k})`}>

          {/* ── Domain halos ── */}
          {domainGroups.map((dg) => {
            if (dg.members.length === 0) return null;
            const cx = dg.members.reduce((s, m) => s + m.x, 0) / dg.members.length;
            const cy = dg.members.reduce((s, m) => s + m.y, 0) / dg.members.length;
            const r = dg.members.reduce((m, p) => Math.max(m, Math.hypot(p.x - cx, p.y - cy)), 0) + 52;
            const minY = Math.min(...dg.members.map((m) => m.y));
            return (
              <g
                key={dg.id}
                className={activeDomain === dg.id ? "xr-domain-active" : undefined}
                onMouseEnter={() => enterDomain(dg.id)}
                onMouseLeave={leaveDomain}
              >
                <ellipse
                  className="xr-domain-halo"
                  cx={cx} cy={cy} rx={r} ry={r * TILT}
                  fill={dg.color} fillOpacity={0.055}
                  stroke={dg.color} strokeOpacity={0.13} strokeWidth={1}
                  filter="url(#xr-halo-blur)"
                />
                <text
                  className="xr-domain-title"
                  x={cx} y={minY - 44}
                  textAnchor="middle"
                  fontFamily="Fraunces, 'Iowan Old Style', Georgia, serif"
                  fontSize={13} fontWeight={300}
                  letterSpacing="0.12em"
                  fill={dg.color} opacity={0.75}
                  style={{ pointerEvents: "none", userSelect: "none" }}
                >
                  {dg.label}
                </text>
                <text
                  x={cx} y={minY - 28}
                  textAnchor="middle"
                  fontFamily="'JetBrains Mono', monospace"
                  fontSize={8} letterSpacing="0.2em"
                  fill={dg.color} opacity={0.38}
                  style={{ pointerEvents: "none", userSelect: "none" }}
                >
                  {dg.members.filter((m) => specIdSet.has(m.id)).length}s
                  {" · "}
                  {dg.members.filter((m) => compIdSet.has(m.id)).length}c
                </text>
              </g>
            );
          })}

          {/* ── Edges ── gradients are defined above in <defs>; dasharray
              "140 10" is uniform across edges so the CSS keyframe shifts
              every path's gap at the same rate ("lights on a highway"). */}
          {renderableEdges.map((p) => {
            // Coherence override takes precedence, then blocker-chain red
            const stroke = p.coherenceOverride
              ? p.coherenceOverride
              : p.inBlockerChain
              ? "#f87171"
              : `url(#${p.gradId})`;
            const edgeOpacity = p.inBlockerChain ? 0.92 : p.opacity;
            const edgeWidth = p.coherenceOverride
              ? Math.max(p.strokeWidth, 1.6)
              : p.inBlockerChain
              ? p.strokeWidth * 1.5
              : p.strokeWidth;
            return (
              <path
                key={p.key}
                className="xr-edge-flow"
                d={p.d}
                fill="none"
                stroke={stroke}
                strokeWidth={edgeWidth}
                strokeOpacity={edgeOpacity}
                strokeLinecap="round"
                strokeDasharray={p.coherenceOverride ? "6 4" : "140 10"}
                style={{ pointerEvents: "none", transition: "stroke-opacity 120ms, stroke-width 120ms" }}
              />
            );
          })}

          {/* ── Nodes ── labels are upright because we project positions, not SVG-rotate */}
          {[
            ...(visible.L7
              ? specs.map((s) => ({ id: s.id, kind: "spec" as const, domain: dominantDomain.get(s.id), compKind: undefined as ComponentKind | undefined }))
              : []),
            ...(visible.L6
              ? components.map((c) => ({ id: c.id, kind: "component" as const, domain: c.domain, compKind: c.componentKind }))
              : []),
          ].map(({ id, kind, domain, compKind }) => {
            const raw = positions.get(id);
            if (!raw) return null;
            const vp = getVPos(raw.x, raw.y);
            const m = mass.get(id) ?? 0;
            const r = orbRadius(m);
            const color = domainColor(domain);

            // Status heat-map: spec nodes use status color, components keep domain color
            const specStatus = kind === "spec" ? specStatusMap.get(id) : undefined;
            const statusFill = specStatus ? STATUS_FILL[specStatus] : color;
            const nodeFill = kind === "spec" ? statusFill : color;

            // Readiness chip for spec nodes
            const readiness = kind === "spec" ? specReadinessMap.get(id) : undefined;

            // Blocked-by chain highlight: tint blocker nodes red
            const isInBlockerChain = blockerChain.has(id);

            // Dim is anchored to focus (stable visual context while hovering
            // neighbors); labels show on either focused or hovered node so
            // the active selection is always tagged. nothing → mass-based.
            const dimKey = selectDimId(hoveredId, focusedId);
            const showLabel =
              id === hoveredId || id === focusedId ||
              ((focusedId == null && hoveredId == null) && m > 4.5);
            const touching = dimKey !== null && (
              id === dimKey ||
              compositeEdges.some((e) =>
                (e.from === dimKey && e.to === id) ||
                (e.to === dimKey && e.from === id)
              )
            );
            // When a blocker chain is active, dim non-related nodes
            const inChainContext = blockerChain.size > 0;
            const chainTouching = isInBlockerChain || id === (hoveredId ?? focusedId);
            const nodeOpacity = dimKey !== null && !touching
              ? 0.08
              : inChainContext && !chainTouching
              ? 0.15
              : 1;

            return (
              <g
                key={id}
                transform={`translate(${vp.x},${vp.y})`}
                style={{ cursor: "pointer", opacity: nodeOpacity, transition: "opacity 200ms" }}
                onMouseEnter={() => { onHover(id); enterDomain(domain); }}
                onMouseLeave={() => { onHover(null); leaveDomain(); }}
                onClick={(ev) => {
                  ev.stopPropagation();
                  const action = nodeClickAction({
                    clickedId: id,
                    focusedId,
                    kind,
                    domain: kind === "component" ? (componentDomain.get(id) ?? domain) : undefined,
                  });
                  if (!action) return;
                  if (action.kind === "focus") onFocus(action.id);
                  else if (action.kind === "navigate-spec") {
                    navigate({ to: "/spec/$specId", params: { specId: action.id } });
                  } else if (action.kind === "navigate-domain") {
                    navigate({ to: "/domain/$domainId", params: { domainId: action.domain } });
                  }
                }}
              >
                {m > 2.5 && (
                  <circle
                    r={r + 5 + m * 0.35}
                    fill={isInBlockerChain ? "#f87171" : nodeFill}
                    fillOpacity={isInBlockerChain ? 0.15 : 0.07}
                    filter="url(#xr-soft-glow)"
                  />
                )}

                {kind === "spec" ? (
                  <>
                    <circle
                      r={r}
                      fill={isInBlockerChain ? "#f87171" : nodeFill}
                      fillOpacity={0.88}
                      stroke={isInBlockerChain ? "#f87171" : nodeFill}
                      strokeWidth={0.6}
                    />
                    {/* PR-Ready composite chip: small colored dot at upper-right */}
                    {readiness && (
                      <circle
                        cx={r * 0.7}
                        cy={-r * 0.7}
                        r={Math.max(2.5, r * 0.28)}
                        fill={READINESS_COLOR[readiness]}
                        stroke="#0d0f1a"
                        strokeWidth={1}
                      />
                    )}
                  </>
                ) : (
                  <>
                    <circle r={r} fill="#0d0f1a" fillOpacity={0.9} stroke={color} strokeWidth={1.5}/>
                    <ComponentKindGlyph kind={compKind ?? "component"} color={color} r={r} />
                  </>
                )}

                {showLabel && (
                  <text
                    x={r + 5} y={3.5}
                    fontFamily="'JetBrains Mono', monospace"
                    fontSize={8} letterSpacing="0.02em"
                    fill="#f0e9d6" fillOpacity={0.72}
                    stroke="#0d0f1a" strokeWidth={3}
                    paintOrder="stroke"
                    style={{ pointerEvents: "none", userSelect: "none" }}
                  >
                    {id}
                  </text>
                )}
              </g>
            );
          })}

        </g>
      </svg>
    </div>
  );
}
