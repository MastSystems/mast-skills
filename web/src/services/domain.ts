import { useQuery } from "@tanstack/react-query";
import { fetchXRayGraph } from "./xray";

export interface DomainComponent {
  id: string;
  name: string;
  domain: string;
}

export interface DomainSpec {
  id: string;
  title: string;
  status: string;
}

export interface DomainProjection {
  domainId: string;
  components: DomainComponent[];
  attachedSpecs: DomainSpec[];
}

export async function fetchDomain(domainId: string): Promise<DomainProjection> {
  const xray = await fetchXRayGraph();
  const components = xray.components.filter((c) => c.domain === domainId);
  const componentIds = new Set(components.map((c) => c.id));
  const attachedSpecIds = new Set<string>();
  for (const e of xray.edges) {
    if (e.kind === "attaches" && componentIds.has(e.to)) {
      attachedSpecIds.add(e.from);
    }
  }
  const attachedSpecs = xray.specs.filter((s) => attachedSpecIds.has(s.id));
  return { domainId, components, attachedSpecs };
}

export function useDomain(domainId: string) {
  return useQuery({
    queryKey: ["domain", domainId],
    queryFn: () => fetchDomain(domainId),
  });
}
