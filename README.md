# DeviceTree Mapper

Rust library for inspecting merged Devicetree source such as Zephyr's generated
`build/zephyr/zephyr.dts`. Read the generated file and pass its contents to
`Devicetree::parse`.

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

## Zephyr hover in Zed

1. Install the server from this repository with `cargo install --path . --locked`.
   Make sure the folder containing `devicetree-mapper-lsp` is on Zed's `PATH`.
   You can also set `lsp.devicetree-mapper.binary.path` to the absolute path to the executable.
2. In Zed's Extensions page, choose **Install Dev Extension** and select `zed-extension`.
3. Open the Zephyr application folder in Zed. Generate `build/zephyr/zephyr.dts`
   with a Zephyr build, then open a C or C++ file and hover over `led0` in
   `DT_ALIAS(led0)` to see the node path and properties.

Hover also works on arguments to `DT_NODELABEL(blue_led)`,
`DT_CHOSEN(zephyr_console)`, and `DT_PATH(leds, led_1)`. Hovering over any
component of a `DT_PATH()` call shows the node at the full path.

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
