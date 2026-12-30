import * as fs from "node:fs/promises";
import * as path from "node:path";
import * as vscode from "vscode";
import { LanguageClient, TransportKind } from "vscode-languageclient/node";
import { getReleaseBinary } from "./server";

const languages = new Set(["c", "cpp"]);
const clients = new Map<string, LanguageClient>();
let pending = Promise.resolve();
let stopping = false;

export function activate(context: vscode.ExtensionContext): void {
  let download: Promise<string> | undefined;

  async function start(document: vscode.TextDocument): Promise<void> {
    const folder = vscode.workspace.getWorkspaceFolder(document.uri);
    if (!folder || !languages.has(document.languageId)) {
      return;
    }

    const key = folder.uri.toString();
    if (clients.has(key)) {
      return;
    }

    const config = vscode.workspace.getConfiguration("devicetreeMapper", folder.uri);
    const configuredPath = config.get<string>("server.path", "").trim();
    let command: string;
    if (configuredPath) {
      if (!path.isAbsolute(configuredPath) || !(await fs.stat(configuredPath)).isFile()) {
        throw new Error("devicetreeMapper.server.path must point to an absolute executable path.");
      }
      command = configuredPath;
    } else {
      download ??= getReleaseBinary(context.globalStorageUri.fsPath).catch((error: unknown) => {
        download = undefined;
        throw error;
      });
      command = await download;
    }

    const buildDirectory = config.get<string>("buildDirectory", "").trim();
    const client = new LanguageClient(
      "devicetreeMapper",
      "DeviceTree Mapper",
      {
        command,
        transport: TransportKind.stdio,
        options: { env: { ...process.env, DEVICETREE_MAPPER_WORKTREE_ROOT: folder.uri.fsPath } },
      },
      {
        workspaceFolder: folder,
        documentSelector: [...languages].map((language) => ({
          scheme: folder.uri.scheme,
          language,
        })),
        initializationOptions: buildDirectory ? { buildDirectory } : {},
        middleware: {
          provideHover(document, position, token, next) {
            const owner = vscode.workspace.getWorkspaceFolder(document.uri);
            return owner?.uri.toString() === key ? next(document, position, token) : null;
          },
        },
      },
    );

    clients.set(key, client);
    try {
      await client.start();
    } catch (error) {
      await stop(key);
      throw error;
    }
  }

  async function startOpenProjects(): Promise<void> {
    const projects = new Map<string, vscode.TextDocument>();
    for (const document of vscode.workspace.textDocuments) {
      const folder = vscode.workspace.getWorkspaceFolder(document.uri);
      if (folder && languages.has(document.languageId)) {
        projects.set(folder.uri.toString(), document);
      }
    }
    await Promise.all([...projects.values()].map((document) => start(document).catch(reportError)));
  }

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((document) => void enqueue(() => start(document))),
    vscode.workspace.onDidChangeWorkspaceFolders(({ removed }) => {
      void enqueue(async () => {
        await Promise.all(removed.map((folder) => stop(folder.uri.toString())));
        await startOpenProjects();
      });
    }),
    vscode.commands.registerCommand("devicetreeMapper.restartServer", () =>
      enqueue(async () => {
        await Promise.all([...clients.keys()].map(stop));
        download = undefined;
        await startOpenProjects();
      }),
    ),
  );
  void enqueue(startOpenProjects);
}

export async function deactivate(): Promise<void> {
  stopping = true;
  await pending;
  await Promise.all([...clients.keys()].map(stop));
}

function enqueue(task: () => Promise<void>): Promise<void> {
  pending = pending.then(async () => {
    if (!stopping) {
      await task();
    }
  }).catch(reportError);
  return pending;
}

async function stop(key: string): Promise<void> {
  const client = clients.get(key);
  clients.delete(key);
  await client?.dispose();
}

function reportError(error: unknown): void {
  const message = error instanceof Error ? error.message : String(error);
  void vscode.window.showErrorMessage("DeviceTree Mapper: " + message);
}
