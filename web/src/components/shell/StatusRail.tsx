import { useLocation } from "@tanstack/react-router";
import { useBoardSpecs } from "@/services/board";
import { useXRayGraph } from "@/services/xray";

export function StatusRail() {
  const { data: specs } = useBoardSpecs();
  const { data: graph } = useXRayGraph();
  const location = useLocation();

  const specCount = specs?.length ?? null;
  const componentCount = graph?.components.length ?? null;

  // Derive focused entity from current route
  let focus: string | null = null;
  const match = location.pathname.match(/^\/spec\/(.+)$/);
  if (match) focus = match[1];
  else if (location.pathname === "/board") focus = "Board";
  else if (location.pathname === "/") focus = "X-Ray";

  return (
    <footer className="flex h-6 items-center justify-between border-t border-border bg-sunken px-6 font-mono text-xs text-text-secondary">
      <span>
        corpus: {specCount ?? "—"} specs
        {componentCount !== null && ` / ${componentCount} components`}
      </span>
      {focus && (
        <span className="text-text-tertiary">{focus}</span>
      )}
    </footer>
  );
}
