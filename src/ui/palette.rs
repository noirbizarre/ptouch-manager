//! The tool palette: the objects that can be added to a label.

use adw::gtk;
use adw::prelude::*;

pub(super) fn build() -> gtk::Box {
    let palette = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["toolbar"])
        .build();
    palette.append(&tool("insert-text-symbolic", "Add Text", "win.add-text"));
    palette.append(&tool("insert-image-symbolic", "Add Image", "win.add-image"));
    palette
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
