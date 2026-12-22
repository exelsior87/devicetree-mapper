use devicetree_mapper::Devicetree;

#[test]
fn resolves_zephyr_aliases_labels_and_parent_links() {
    let tree = Devicetree::parse(
        r#"
        /dts-v1/;
        / {
            aliases {
                led0 = &green_led;
                status-led = &{/leds/led@0};
                second-led = "/other/led@0";
                missing-led = &missing;
            };
            leds {
                green_led: status: led@0 {
                    gpios = <&gpio0 5 0>;
                    label = "Green LED";
                };
            };
            other {
                led@0 {};
            };
            gpio0: gpio { gpio-controller; };
            after-children = "root property";
        };
        "#,
    )
    .unwrap();

    let id = tree.node_by_label("green_led").unwrap();
    let node = tree.node(id).unwrap();
    let parent = node.parent.unwrap();
    let other_led = tree.node_by_path("/other/led@0").unwrap();
    assert_eq!(tree.node_by_label("status"), Some(id));
    assert_eq!(tree.node_by_alias("led0"), Some(id));
    assert_eq!(tree.node_by_zephyr_alias("status_led"), Some(id));
    assert_eq!(tree.node_by_zephyr_alias("second_led"), Some(other_led));
    assert_eq!(tree.node_by_alias("missing-led"), None);
    assert_ne!(id, other_led);
    assert_eq!(tree.path(id).as_deref(), Some("/leds/led@0"));
    assert_eq!(tree.node_by_path("/leds/led@0"), Some(id));
    assert_eq!(tree.node_by_path("/leds/led@0/"), None);
    assert_eq!(tree.node(parent).unwrap().children, [id]);
    let root = tree.node(tree.root()).unwrap();
    assert_eq!(tree.path(tree.root()).as_deref(), Some("/"));
    assert_eq!(root.parent, None);
    assert!(root.property("after-children").is_some());
    assert_eq!(
        node.property("gpios").unwrap().value.as_deref(),
        Some("<&gpio0 5 0>")
    );
}

#[test]
fn preserves_property_values_and_ignores_structural_markers_in_comments_and_strings() {
    let tree = Devicetree::parse(
        r#"
        / /* opening */ {
            #address-cells = <1>;
            gpio-controller;
            ranges;
            caption: label = "한글 \"LED\"; } /* literal */ // literal";
            multiline = <0x0
                         0x1>,
                         <0x2 /* ; } */ 0x3>;
            data = [00 ff];
            target = <&{/devices/gpio@0} 5>;
            // } ;
            devices { gpio@0 {}; } ;
        } ;
        "#,
    )
    .unwrap();

    let root = tree.node(tree.root()).unwrap();
    assert_eq!(
        root.property("#address-cells").unwrap().value.as_deref(),
        Some("<1>")
    );
    assert_eq!(root.property("gpio-controller").unwrap().value, None);
    assert_eq!(root.property("ranges").unwrap().value, None);
    let label = root.property("label").unwrap();
    assert_eq!(label.labels, ["caption"]);
    assert_eq!(
        label.value.as_deref(),
        Some(r#""한글 \"LED\"; } /* literal */ // literal""#)
    );
    let multiline = root
        .property("multiline")
        .unwrap()
        .value
        .as_deref()
        .unwrap();
    assert!(multiline.contains('\n'));
    assert!(multiline.contains("<0x2 /* ; } */ 0x3>"));
    assert_eq!(
        root.property("data").unwrap().value.as_deref(),
        Some("[00 ff]")
    );
    assert_eq!(
        root.property("target").unwrap().value.as_deref(),
        Some("<&{/devices/gpio@0} 5>")
    );
}

#[test]
fn reports_invalid_structure_with_source_locations() {
    let missing_semicolon = Devicetree::parse("/ {\n  item = <1>\n};").unwrap_err();
    assert_eq!((missing_semicolon.line, missing_semicolon.column), (3, 1));
    assert!(missing_semicolon.message.contains("expected ';'"));

    let malformed_inputs = [
        "/ { item = ; };",
        "/ { item = \"unterminated; };",
        "/ { /* unterminated",
        "/ { child {}; ",
        "/ { duplicate: a {}; duplicate: b {}; };",
        "/ {}; &node {};",
    ];
    for source in malformed_inputs {
        assert!(Devicetree::parse(source).is_err(), "{source}");
    }
}
