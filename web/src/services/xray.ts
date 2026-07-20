// Service layer for the X-Ray view: query dispatch + React hook binding.

import { useQuery } from "@tanstack/react-query";
import type { GraphQLClient } from "graphql-request";
import { XRayGraph } from "@/domain";
import { XRayCorpusQueryDoc } from "@/domain/queries";
import { gqlClient } from "@/lib/client";

export async function fetchXRayGraph(
  client: GraphQLClient = gqlClient,
): Promise<XRayGraph> {
  return XRayGraph.fromGraphQL(await client.request(XRayCorpusQueryDoc));
}

export function useXRayGraph() {
  return useQuery<XRayGraph>({
    queryKey: ["xray-graph"],
    queryFn: () => fetchXRayGraph(),
  });
}
