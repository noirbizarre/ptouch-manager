//! The label canvas. So far a placeholder where the label will be drawn.

use adw::gtk;
use adw::prelude::*;

pub(super) fn build() -> adw::Clamp {
    let placeholder = gtk::Label::builder()
        .label("Label editing is not available yet.")
        .wrap(true)
        .justify(gtk::Justification::Center)
        .margin_top(36)
        .margin_bottom(36)
        .margin_start(12)
        .margin_end(12)
        .build();
    let label = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["card"])
        .valign(gtk::Align::Center)
        .vexpand(true)
        .build();
    label.append(&placeholder);

    adw::Clamp::builder()
        .child(&label)
        .maximum_size(600)
        .hexpand(true)
        .vexpand(true)
        .margin_start(12)
        .margin_end(12)
        .build()
}
