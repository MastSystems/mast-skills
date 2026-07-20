// Service layer for the Board view: query dispatch + React hook binding.
// Domain is the entity vocabulary; services are how views obtain those
// entities. The view never touches GraphQL or TanStack Query directly.

import { useQuery } from "@tanstack/react-query";
import type { GraphQLClient } from "graphql-request";
import { BoardSpec } from "@/domain";
import { BoardCorpusQueryDoc } from "@/domain/queries";
import { gqlClient } from "@/lib/client";

export async function fetchBoardSpecs(
  client: GraphQLClient = gqlClient,
): Promise<ReadonlyArray<BoardSpec>> {
  const proto = await client.request(BoardCorpusQueryDoc);
  return proto.specs.map((s) => BoardSpec.fromGraphQL(s));
}

export function useBoardSpecs() {
  return useQuery<ReadonlyArray<BoardSpec>>({
    queryKey: ["board-specs"],
    queryFn: () => fetchBoardSpecs(),
  });
}
