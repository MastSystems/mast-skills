import * as fs from "fs";
import * as path from "path";
import { ExtensionContext, workspace, window, WorkspaceFolder } from "vscode";
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from "vscode-languageclient/node";
import type { InitializeParams } from "vscode-languageclient";

/**
 * The mast LSP server advertises `position_encoding: utf-8` because its
 * AsciiBuffer guarantees byte offsets == utf-8 code points == utf-16 code
 * units — see lsp/AGENTS.md. vscode-languageclient hardcodes a check that
 * accepts only `utf-16` from the server (client.js doInitialize), and the
 * check ignores client capabilities. To reconcile this without touching the
 * server (which would amend `lsp-adapter` R1's golden-pinned capabilities),
 * we monkey-patch the client's `doInitialize` after construction so it wraps
 * `connection.initialize` to rewrite the encoding label before the library's
 * hardcoded validation sees it. Safe for ASCII-only content.
 */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function patchUtf8PositionEncoding(c: LanguageClient): void {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const anyClient = c as any;
  const original = anyClient.doInitialize.bind(anyClient);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  anyClient.doInitialize = async (connection: any, initParams: InitializeParams) => {
    const originalInitialize = connection.initialize.bind(connection);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    connection.initialize = async (params: any) => {
      const result = await originalInitialize(params);
      if (result?.capabilities?.positionEncoding === "utf-8") {
        result.capabilities.positionEncoding = "utf-16";
      }
      return result;
    };
    return original(connection, initParams);
  };
}

const LANGUAGE_IDS = ["mspec", "march", "mtypes"] as const;
const DEFAULT_PATH = "mast";

let client: LanguageClient | undefined;

export function activate(context: ExtensionContext): void {
  const config = workspace.getConfiguration("mast");
  const configured = config.get<string>("path", DEFAULT_PATH);
  const mastPath =
    configured === DEFAULT_PATH ? autoDetectMast() ?? DEFAULT_PATH : resolveMastPath(configured);

  // Stdio is the implicit transport when no `transport` field is set.
  // Specifying TransportKind.stdio would cause vscode-languageclient to
  // append `--stdio` to args, which `mast lsp` rejects.
  const serverOptions: ServerOptions = {
    run:   { command: mastPath, args: ["lsp"] },
    debug: { command: mastPath, args: ["lsp"] },
  };

  const clientOptions: LanguageClientOptions = {
    documentSelector: LANGUAGE_IDS.map((language) => ({ scheme: "file", language })),
    synchronize: {
      fileEvents: workspace.createFileSystemWatcher("**/*.{mspec,march,mtypes}"),
    },
    outputChannelName: "mast LSP",
  };

  client = new LanguageClient("mast", "mast language server", serverOptions, clientOptions);
  patchUtf8PositionEncoding(client);

  client.start().catch((err) => {
    window.showErrorMessage(
      `mast LSP failed to start (command: ${mastPath} lsp). ` +
      `Set 'mast.path' to a working mast binary, or install one from https://github.com/MastSystems/mast-skills. ` +
      `Error: ${err instanceof Error ? err.message : String(err)}`,
    );
  });

  const localClient = client;
  context.subscriptions.push({ dispose: () => localClient.stop() });
}

export function deactivate(): Thenable<void> | undefined {
  return client?.stop();
}

/**
 * Resolve `mast.path`: absolute paths are honored verbatim; relative paths are
 * resolved against the first workspace folder so that `./bin/mast` works for
 * repos that ship the POSIX shim. Bare names (e.g. `mast`) are returned as-is
 * so the system PATH is consulted.
 */
function resolveMastPath(raw: string): string {
  if (path.isAbsolute(raw)) return raw;
  if (raw.startsWith(".") || raw.includes(path.sep)) {
    const folder: WorkspaceFolder | undefined = workspace.workspaceFolders?.[0];
    if (folder) return path.resolve(folder.uri.fsPath, raw);
  }
  return raw;
}

/**
 * When `mast.path` is left at its default, probe the workspace for a usable
 * binary so the extension Just Works in a freshly-checked-out clone. Probes:
 *   1. `target/release/mast` (preferred — what `cargo build --release` emits)
 *   2. `target/debug/mast`   (fallback for active development)
 *   3. `./bin/mast`          (the POSIX shim that fetches a pinned release)
 * Returns null if none are found, so the caller falls back to PATH lookup.
 */
function autoDetectMast(): string | null {
  const folder: WorkspaceFolder | undefined = workspace.workspaceFolders?.[0];
  if (!folder) return null;
  const root = folder.uri.fsPath;
  const candidates = [
    path.join(root, "target", "release", "mast"),
    path.join(root, "target", "debug", "mast"),
    path.join(root, "bin", "mast"),
  ];
  for (const candidate of candidates) {
    try {
      const stat = fs.statSync(candidate);
      if (stat.isFile()) return candidate;
    } catch {
      /* not found — try next */
    }
  }
  return null;
}
