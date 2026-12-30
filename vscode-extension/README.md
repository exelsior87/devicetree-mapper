# DeviceTree Mapper

Inspect your Zephyr build's Devicetree from C and C++ in Visual Studio Code.
Hover over a `DT_ALIAS`, `DT_NODELABEL`, `DT_CHOSEN`, or `DT_PATH` argument to
see the resolved node, its path and properties, and the source `zephyr.dts`.

## Getting started

1. Build your Zephyr application and open its folder in VS Code.
2. Open a C or C++ file and hover over an argument such as `led0` in `DT_ALIAS(led0)`.
3. Open **View > Output** and select **DeviceTree Mapper** to check which DTS was selected.

The extension downloads the language server from [GitHub Releases](https://github.com/exelsior87/devicetree-mapper/releases)
for Windows x64, Linux x64, macOS Intel, and macOS Apple Silicon. In remote
workspaces the binary runs on the workspace host.

## Settings

The server checks `build/zephyr/zephyr.dts` and `build/*/zephyr/zephyr.dts` by
default. To pin a build, set `devicetreeMapper.buildDirectory` in your workspace
settings. Relative paths are resolved from the Zephyr application folder.

```json
{
  "devicetreeMapper.buildDirectory": "build/debug"
}
```

Run **DeviceTree Mapper: Restart Language Server** after changing the setting.
For local LSP development, set `devicetreeMapper.server.path` to the absolute
path of a `devicetree-mapper-lsp` executable on the extension host.

## Package from source

From `vscode-extension/`, run `npm ci` and `npm run package`. Use **Extensions:
Install from VSIX...** in the Command Palette to install the resulting package.
