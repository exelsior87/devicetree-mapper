# DeviceTree Mapper

DeviceTree Mapper is an extension for Zed and Visual Studio Code that inspects
the Devicetree used by your Zephyr build. Hover over a Devicetree macro argument
in C or C++ to see the resolved node, its path and properties, and the generated
`zephyr.dts` file it came from.

## Getting started

### Zed

1. Install **DeviceTree Mapper** from Zed's Extensions page.
2. Build your Zephyr application, then open the application folder in Zed.
3. In a C or C++ file, hover over `led0` in `DT_ALIAS(led0)` to inspect the LED
   node.

```c
#include <zephyr/devicetree.h>

#define LED_NODE DT_ALIAS(led0)
```

The extension can download the language server from GitHub Releases on Windows
x86-64, Linux x86-64, and macOS (Intel and Apple Silicon).

### Visual Studio Code

See the [VS Code extension guide](vscode-extension/README.md) for installation,
settings, and VSIX packaging.

## Supported macros

| Macro | Example | Looks up |
| --- | --- | --- |
| `DT_ALIAS` | `DT_ALIAS(led0)` | A node by alias |
| `DT_NODELABEL` | `DT_NODELABEL(blue_led)` | A node by label |
| `DT_CHOSEN` | `DT_CHOSEN(zephyr_console)` | A node referenced by `/chosen` |
| `DT_PATH` | `DT_PATH(leds, led_1)` | The node at the full path, from any argument |

## Build selection

On startup, the server looks for `build/zephyr/zephyr.dts` and
`build/*/zephyr/zephyr.dts`. It selects the candidate with the newest ELF
modification time, using `CONFIG_KERNEL_BIN_NAME` in the sibling `.config` to
find the ELF. If the ELF is unavailable, it uses the DTS modification time
for that candidate. Check Zed's language server logs to see the selected path.

To pin a build directory, set `buildDirectory` in the Zephyr project's
`.zed/settings.json`. Relative paths are resolved from the opened project folder.

```json
{
  "lsp": {
    "devicetree-mapper": {
      "initialization_options": { "buildDirectory": "build/debug" }
    }
  }
}
```

This example reads `build/debug/zephyr/zephyr.dts`. Restart the language server
after changing the build directory or to run automatic selection again.
Rebuilding at the same path refreshes the
DTS on the next Devicetree hover. The server receives source edits while you
type, so hovers also work before you save the C or C++ file.

If you configured an explicit `languages.C.language_servers` or
`languages.C++.language_servers` list, include `devicetree-mapper` alongside
`clangd` to enable both servers.

## Development

To load the extension from this repository, choose **Install Dev Extension**
in Zed and select `zed-extension`. For local language server development, run
`cargo install --path . --locked` from the repository root. The extension checks
`lsp.devicetree-mapper.binary.path` first, then looks for `devicetree-mapper-lsp`
on Zed's `PATH`, and finally tries GitHub Releases.

### Rust parser

The Rust library parses merged Devicetree source. Pass the contents of a
generated file such as `build/zephyr/zephyr.dts` to `Devicetree::parse`.

```rust
use devicetree_mapper::Devicetree;

let tree = Devicetree::parse(r#"
    /dts-v1/;
    / {
        aliases { led0 = &green_led; };
        leds {
            green_led: led_0 {
                gpios = <&gpio0 5 0>;
                label = "Green LED";
            };
        };
        gpio0: gpio { gpio-controller; };
    };
"#)?;

if let Some(id) = tree.node_by_zephyr_alias("led0") {
    let node = tree.node(id).unwrap();
    assert_eq!(tree.path(id).as_deref(), Some("/leds/led_0"));
    assert_eq!(node.property("gpios").unwrap().value.as_deref(), Some("<&gpio0 5 0>"));
}
# Ok::<(), devicetree_mapper::ParseError>(())
```

Use `node_by_path`, `node_by_label`, or `node_by_alias` for lookups with DTS
names. Use `node_by_zephyr_alias` with a `DT_ALIAS()` argument. Node IDs link
parents and children. Property values retain their DTS text, including cell
arrays and references. Flag properties have `value: None`.

The parser expects a single merged root and an optional `/dts-v1/;` header.
Resolve includes, overlays, and delete directives in the Devicetree build
before parsing. Cell and byte arrays remain source text.

Run `cargo test` to verify the parser.
