import type { CodegenConfig } from "@graphql-codegen/cli";

// Schema source is overridable so Bazel can pass a sandboxed path while
// `pnpm dev`/`pnpm codegen` keep using the workspace-relative default.
const schemaPath = process.env.MAST_SCHEMA_PATH ?? "../schema.graphql";
const outputDir = process.env.MAST_CODEGEN_OUT ?? "./src/generated/";

const config: CodegenConfig = {
  schema: schemaPath,
  documents: ["src/**/*.{ts,tsx}", "!src/generated/**"],
  generates: {
    [outputDir]: {
      preset: "client",
      plugins: [],
      config: {
        useTypeImports: true,
      },
    },
  },
  ignoreNoDocuments: true,
};

export default config;
