import { randomUUID } from "node:crypto";
import * as fs from "node:fs/promises";
import * as path from "node:path";

const repo = "exelsior87/devicetree-mapper";
const binaryName = process.platform === "win32" ? "devicetree-mapper-lsp.exe" : "devicetree-mapper-lsp";
const releaseAssets: Record<string, string> = {
  "win32-x64": "devicetree-mapper-lsp-windows-x86_64.exe",
  "linux-x64": "devicetree-mapper-lsp-linux-x86_64",
  "darwin-x64": "devicetree-mapper-lsp-macos-x86_64",
  "darwin-arm64": "devicetree-mapper-lsp-macos-aarch64",
};

interface Release {
  tag_name: string;
  assets: Array<{ name: string; browser_download_url: string }>;
}

export async function getReleaseBinary(storagePath: string): Promise<string> {
  const platform = process.platform + "-" + process.arch;
  const assetName = releaseAssets[platform];
  if (!assetName) {
    throw new Error("No language server release for " + platform + ". Set devicetreeMapper.server.path to use a local binary.");
  }

  const storage = path.join(storagePath, platform);
  try {
    const metadata = await download("https://api.github.com/repos/" + repo + "/releases/latest", 15_000);
    const release = await metadata.json() as Release;
    if (!/^v\d[\w.+-]*$/.test(release.tag_name)) {
      throw new Error("GitHub returned an invalid release tag.");
    }
    const asset = release.assets.find(({ name }) => name === assetName);
    if (!asset) {
      throw new Error(release.tag_name + " is missing the release asset " + assetName + ".");
    }

    const directory = path.join(storage, release.tag_name);
    const executable = path.join(directory, binaryName);
    if (await fileTimestamp(executable) !== undefined) {
      return executable;
    }

    await fs.mkdir(directory, { recursive: true });
    const temporary = path.join(directory, randomUUID() + ".download");
    try {
      const response = await download(asset.browser_download_url, 60_000);
      await fs.writeFile(temporary, Buffer.from(await response.arrayBuffer()), { mode: 0o755, flag: "wx" });
      await fs.rename(temporary, executable).catch(async (error: unknown) => {
        // Another extension host may already have installed this release.
        if (await fileTimestamp(executable) === undefined) {
          throw error;
        }
      });
      return executable;
    } finally {
      await fs.rm(temporary, { force: true }).catch(() => undefined);
    }
  } catch (error) {
    const cached = await findCachedBinary(storage);
    if (cached) {
      return cached;
    }
    throw error;
  }
}

async function download(url: string, timeout: number): Promise<Response> {
  if (new URL(url).protocol !== "https:") {
    throw new Error("GitHub Release downloads require HTTPS.");
  }
  const response = await fetch(url, {
    headers: { "User-Agent": "devicetree-mapper-vscode" },
    signal: AbortSignal.timeout(timeout),
  });
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error("GitHub Release request failed with HTTP " + response.status + ".");
  }
  return response;
}

async function findCachedBinary(storage: string): Promise<string | undefined> {
  const entries = await fs.readdir(storage, { withFileTypes: true }).catch(() => []);
  let newest: { file: string; modified: number } | undefined;
  for (const entry of entries) {
    if (!entry.isDirectory()) {
      continue;
    }
    const file = path.join(storage, entry.name, binaryName);
    const modified = await fileTimestamp(file);
    if (modified !== undefined && (!newest || modified > newest.modified)) {
      newest = { file, modified };
    }
  }
  return newest?.file;
}

async function fileTimestamp(file: string): Promise<number | undefined> {
  const stat = await fs.stat(file).catch(() => undefined);
  return stat?.isFile() ? stat.mtimeMs : undefined;
}
