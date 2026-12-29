//! The tool palette: the objects that can be added to a label.

use adw::prelude::*;
use adw::{gio, gtk};

pub(super) fn build() -> gtk::Box {
    let palette = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["toolbar"])
        .build();
    palette.append(&tool("insert-text-symbolic", "Add Text", "win.add-text"));
    palette.append(&tool("insert-image-symbolic", "Add Image", "win.add-image"));
    palette.append(&shapes());
    palette
}

/// One button for the lines, shapes and frames, so that the palette stays short.
fn shapes() -> gtk::MenuButton {
    let menu = gio::Menu::new();
    for (label, action) in [
        ("_Line", "win.add-line"),
        ("_Rectangle", "win.add-rectangle"),
        ("_Ellipse", "win.add-ellipse"),
        ("_Triangle", "win.add-triangle"),
        ("_Frame", "win.add-frame"),
    ] {
        menu.append(Some(label), Some(action));
    }
    let button = gtk::MenuButton::builder()
        .icon_name("x-office-drawing-symbolic")
        .tooltip_text("Add Line, Shape or Frame")
        .menu_model(&menu)
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Add Line, Shape or Frame")]);
    button
}

fn tool(icon: &str, name: &str, action: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(name)
        .action_name(action)
        .build();
    // An icon alone gives a screen reader nothing to announce.
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}
