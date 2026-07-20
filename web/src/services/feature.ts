import { useQuery } from "@tanstack/react-query";
import type { GraphQLClient } from "graphql-request";
import { SpecNeighborhood } from "@/domain";
import { SpecNeighborhoodQueryDoc } from "@/domain/queries";
import { gqlClient } from "@/lib/client";

export async function fetchSpecNeighborhood(
  id: string,
  client: GraphQLClient = gqlClient,
): Promise<SpecNeighborhood | null> {
  const wire = await client.request(SpecNeighborhoodQueryDoc, { id });
  return SpecNeighborhood.fromWire(wire);
}

export function useSpecNeighborhood(id: string) {
  return useQuery<SpecNeighborhood | null>({
    queryKey: ["spec-neighborhood", id],
    queryFn: () => fetchSpecNeighborhood(id),
  });
}
