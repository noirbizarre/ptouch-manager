//! The module boundaries described in AGENTS.md.
//!
//! A source scan rather than the type system, because a binary-only crate has
//! no crate boundary that could enforce them.

use std::path::Path;

use rstest::rstest;

const TOOLKIT: &[&str] = &["gtk::", "adw::", "gtk4::", "libadwaita::"];
const USB: &[&str] = &["rusb::", "PtouchDevice"];

#[rstest]
#[case::printers_know_nothing_of_the_interface("printer", TOOLKIT)]
#[case::the_views_never_touch_usb("ui", USB)]
#[case::labels_know_nothing_of_the_interface("document", TOOLKIT)]
#[case::editing_knows_nothing_of_the_interface("editor", TOOLKIT)]
#[case::labels_know_nothing_of_usb("document", USB)]
fn a_module_respects_its_boundary(#[case] module: &str, #[case] forbidden: &[&str]) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(module);
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        // A nested directory would fail to read here, which is the reminder to
        // make this walk recursive.
        let source = std::fs::read_to_string(&path).unwrap();
        for needle in forbidden {
            assert!(
                !source.contains(needle),
                "{} must not use `{needle}`",
                path.display()
            );
        }
    }
}
