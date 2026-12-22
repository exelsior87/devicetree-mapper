use std::fmt::Write;
use std::path::Path;

use devicetree_mapper::{Devicetree, Node, NodeId};

pub fn hover(tree: &Devicetree, id: NodeId, source: &Path) -> Option<String> {
    let node = tree.node(id)?;
    let name = node.labels.first().unwrap_or(&node.name);
    let path = tree.path(id)?;
    let gpio = node
        .property("gpios")
        .and_then(|property| property.value.as_deref())
        .and_then(|value| Gpio::resolve(tree, value));
    let mut markdown = format!("**{name}**\n\nDevice Tree · `{path}`\n");

    if !node.properties.is_empty() {
        markdown.push_str("\n**Properties**\n~~~dts\n");
        let properties = node.property("label").into_iter().chain(
            node.properties
                .iter()
                .filter(|property| property.name != "label"),
        );
        for property in properties {
            for label in &property.labels {
                write!(markdown, "{label}: ").unwrap();
            }
            markdown.push_str(&property.name);
            if let Some(value) = &property.value {
                if let Some(gpio) = gpio.as_ref().filter(|_| property.name == "gpios") {
                    write!(
                        markdown,
                        " = {} {} {}",
                        gpio.reference, gpio.pin, gpio.flags
                    )
                    .unwrap();
                } else {
                    write!(markdown, " = {value}").unwrap();
                }
            }
            markdown.push('\n');
        }
        markdown.push_str("~~~\n");
    }

    if let Some(gpio) = gpio {
        markdown.push_str("\n**GPIO Controller**\n~~~text\n");
        writeln!(markdown, "Node    : {}", gpio.name).unwrap();
        if let Some((address, root_address)) = gpio.address {
            if root_address {
                writeln!(markdown, "Address : 0x{address:x}").unwrap();
            } else {
                writeln!(markdown, "Address : 0x{address:x} (parent bus)").unwrap();
            }
        }
        writeln!(markdown, "Pin     : {}\n~~~", gpio.pin).unwrap();
    }

    let source = source
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    write!(markdown, "\n**Source:** `{source}`").unwrap();
    Some(markdown)
}

struct Gpio<'a> {
    reference: &'a str,
    name: &'a str,
    pin: u32,
    flags: &'a str,
    address: Option<(u64, bool)>,
}

impl<'a> Gpio<'a> {
    fn resolve(tree: &'a Devicetree, value: &'a str) -> Option<Self> {
        let mut cells = cells(value)?;
        let reference = cells.next()?;
        let target = reference.strip_prefix('&')?;
        let id = if let Some(path) = target
            .strip_prefix('{')
            .and_then(|path| path.strip_suffix('}'))
        {
            tree.node_by_path(path)?
        } else {
            tree.node_by_label(target)?
        };
        let controller = tree.node(id)?;
        if controller.property("gpio-controller").is_none()
            || single_cell(controller, "#gpio-cells") != Some(2)
        {
            return None;
        }
        let pin = number(cells.next()?)?;
        let flags = cells.next()?;
        if cells.next().is_some() {
            return None;
        }
        let flags = match number(flags) {
            Some(0) => "GPIO_ACTIVE_HIGH",
            Some(1) => "GPIO_ACTIVE_LOW",
            _ => flags,
        };
        let name = controller
            .labels
            .first()
            .map_or(controller.name.as_str(), String::as_str);
        Some(Self {
            reference,
            name,
            pin,
            flags,
            address: reg_address(tree, controller),
        })
    }
}

fn cells(value: &str) -> Option<impl Iterator<Item = &str>> {
    Some(
        value
            .strip_prefix('<')?
            .strip_suffix('>')?
            .split_ascii_whitespace(),
    )
}

fn number(value: &str) -> Option<u32> {
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).ok()
    } else if let Some(octal) = value.strip_prefix('0').filter(|rest| !rest.is_empty()) {
        u32::from_str_radix(octal, 8).ok()
    } else {
        value.parse().ok()
    }
}

fn single_cell(node: &Node, property: &str) -> Option<u32> {
    let mut cells = cells(node.property(property)?.value.as_deref()?)?;
    let value = number(cells.next()?)?;
    cells.next().is_none().then_some(value)
}

fn reg_address(tree: &Devicetree, node: &Node) -> Option<(u64, bool)> {
    let mut bus = tree.node(node.parent?)?;
    let (first_reg, _) = node
        .property("reg")?
        .value
        .as_deref()?
        .strip_prefix('<')?
        .split_once('>')?;
    let mut reg = first_reg.split_ascii_whitespace();
    let address_cells = if bus.property("#address-cells").is_some() {
        single_cell(bus, "#address-cells")?
    } else {
        2
    };
    let address = match address_cells {
        1 => u64::from(number(reg.next()?)?),
        2 => (u64::from(number(reg.next()?)?) << 32) | u64::from(number(reg.next()?)?),
        _ => return None,
    };
    while let Some(parent) = bus.parent {
        let identity_ranges = bus.property("ranges").is_some_and(|ranges| {
            ranges
                .value
                .as_deref()
                .is_none_or(|value| cells(value).is_some_and(|mut cells| cells.next().is_none()))
        });
        if !identity_ranges {
            return Some((address, false));
        }
        bus = tree.node(parent)?;
    }
    Some((address, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_led_with_controller_and_source() {
        let source = r#"
            / {
                aliases { led0 = &green_led; };
                #address-cells = <1>;
                #size-cells = <1>;
                leds {
                    green_led: led_0 {
                        gpios = <&gpioa 0x5 0x0>;
                        label = "User LED";
                    };
                };
                gpioa: gpio@40020000 {
                    gpio-controller;
                    #gpio-cells = <2>;
                    reg = <0x40020000 0x400>;
                };
            };
        "#;
        let tree = Devicetree::parse(source).unwrap();
        let id = tree.node_by_alias("led0").unwrap();
        let markup = hover(&tree, id, Path::new("build/zephyr/zephyr.dts")).unwrap();
        assert_eq!(
            markup,
            concat!(
                "**green_led**\n\nDevice Tree · ",
                "\u{60}/leds/led_0\u{60}\n\n",
                "**Properties**\n~~~dts\n",
                "label = \"User LED\"\ngpios = &gpioa 5 GPIO_ACTIVE_HIGH\n~~~\n\n",
                "**GPIO Controller**\n~~~text\n",
                "Node    : gpioa\nAddress : 0x40020000\nPin     : 5\n~~~\n\n",
                "**Source:** \u{60}build/zephyr/zephyr.dts\u{60}",
            )
        );
    }

    #[test]
    fn keeps_unresolved_gpio_properties_and_marks_bus_addresses() {
        let source = r#"
            / {
                #address-cells = <1>;
                bus {
                    #address-cells = <2>;
                    #size-cells = <0>;
                    gpio: gpio@100002000 {
                        gpio-controller;
                        #gpio-cells = <2>;
                        reg = <0x1 0x2000>, <0 0x4000>;
                    };
                    input {
                        gpios = <&gpio 0x12 1>;
                    };
                    other {
                        gpios = <&unknown 1 0>;
                    };
                };
            };
        "#;
        let tree = Devicetree::parse(source).unwrap();
        let path = Path::new("zephyr.dts");
        let markup = hover(&tree, tree.node_by_path("/bus/input").unwrap(), path).unwrap();
        assert!(markup.contains("gpios = &gpio 18 GPIO_ACTIVE_LOW"));
        assert!(markup.contains("0x100002000 (parent bus)"));

        let markup = hover(&tree, tree.node_by_path("/bus/other").unwrap(), path).unwrap();
        assert!(markup.contains("gpios = <&unknown 1 0>"));
        assert!(!markup.contains("GPIO Controller"));
    }
}
