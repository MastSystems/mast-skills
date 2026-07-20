import { GraphQLClient } from "graphql-request";

export const gqlClient = new GraphQLClient(new URL("/graphql", window.location.origin).toString());
