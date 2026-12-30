//! The tool palette: the objects that can be added to a label.

use crate::i18n::fl;
use adw::gtk;
use adw::prelude::*;

pub(super) fn build() -> gtk::Box {
    let palette = gtk::Box::builder()
        .halign(gtk::Align::Center)
        // Not the `toolbar` style: its spacing makes the tools wider than the
        // narrowest window.
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    palette.append(&tool(
        "insert-text-symbolic",
        &fl!("add-text"),
        "win.add-text",
    ));
    palette.append(&tool(
        "insert-image-symbolic",
        &fl!("add-image"),
        "win.add-image",
    ));
    for (icon, name, action) in [
        (Icon::Line, fl!("add-line"), "win.add-line"),
        (Icon::Rectangle, fl!("add-rectangle"), "win.add-rectangle"),
        (Icon::Ellipse, fl!("add-ellipse"), "win.add-ellipse"),
        (Icon::Triangle, fl!("add-triangle"), "win.add-triangle"),
        (Icon::Frame, fl!("add-frame"), "win.add-frame"),
        (Icon::Table, fl!("add-table"), "win.add-table"),
        (Icon::Barcode, fl!("add-barcode"), "win.add-barcode"),
        (Icon::QrCode, fl!("add-qr-code"), "win.add-qr-code"),
    ] {
        palette.append(&button(&drawn(icon), &name, action));
    }
    palette
}

/// The tools the icon theme has no picture for.
#[derive(Debug, Clone, Copy)]
enum Icon {
    Line,
    Rectangle,
    Ellipse,
    Triangle,
    Frame,
    Table,
    Barcode,
    QrCode,
}

/// A picture drawn in the colour of the text, so that it follows the theme and
/// fades with a disabled button, as symbolic icons do.
fn drawn(icon: Icon) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(16)
        .content_height(16)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    area.set_draw_func(move |area, context, _, _| {
        let color = area.color();
        context.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            color.alpha().into(),
        );
        context.set_line_width(1.5);
        // The codes are made of filled squares and bars.
        let block = |x: f64, y: f64, width: f64, height: f64| {
            context.rectangle(x, y, width, height);
            let _ = context.fill();
        };
        match icon {
            Icon::Line => {
                context.move_to(2.0, 14.0);
                context.line_to(14.0, 2.0);
            }
            Icon::Rectangle => context.rectangle(1.75, 3.75, 12.5, 8.5),
            Icon::Ellipse => context.arc(8.0, 8.0, 6.25, 0.0, std::f64::consts::TAU),
            Icon::Triangle => {
                context.move_to(8.0, 2.0);
                context.line_to(14.5, 13.25);
                context.line_to(1.5, 13.25);
                context.close_path();
            }
            // Two lines, to tell it from a rectangle.
            Icon::Frame => {
                context.rectangle(0.75, 2.75, 14.5, 10.5);
                context.rectangle(3.75, 5.75, 8.5, 4.5);
            }
            Icon::Table => {
                context.rectangle(1.75, 2.75, 12.5, 10.5);
                context.move_to(1.75, 6.25);
                context.line_to(14.25, 6.25);
                context.move_to(1.75, 9.75);
                context.line_to(14.25, 9.75);
                context.move_to(8.0, 2.75);
                context.line_to(8.0, 13.25);
            }
            Icon::Barcode => {
                for (x, width) in [(1.0, 2.0), (4.0, 1.0), (6.0, 3.0), (10.0, 1.0), (12.0, 3.0)] {
                    block(x, 3.0, width, 10.0);
                }
            }
            Icon::QrCode => {
                for (x, y) in [(2.75, 2.75), (10.25, 2.75), (2.75, 10.25)] {
                    context.rectangle(x, y, 3.0, 3.0);
                }
                // Before the first block, which would fill them.
                let _ = context.stroke();
                for (x, y) in [
                    (9.0, 9.0),
                    (12.5, 9.0),
                    (10.75, 10.75),
                    (9.0, 12.5),
                    (12.5, 12.5),
                ] {
                    block(x, y, 1.75, 1.75);
                }
            }
        }
        // Fails only for a broken surface, which GTK reports itself.
        let _ = context.stroke();
    });
    area
}

fn tool(icon: &str, name: &str, action: &str) -> gtk::Button {
    button(&gtk::Image::from_icon_name(icon), name, action)
}

fn button(icon: &impl IsA<gtk::Widget>, name: &str, action: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(icon)
        .tooltip_text(name)
        .action_name(action)
        .css_classes(["flat"])
        .build();
    // An icon alone gives a screen reader nothing to announce, and a child of
    // its own loses the look of an icon button.
    button.add_css_class("image-button");
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gtk::test]
    fn each_tool_has_a_button_of_its_own() {
        let palette = build();
        let mut actions = Vec::new();
        let mut child = palette.first_child();
        while let Some(widget) = child {
            let button = widget.downcast_ref::<gtk::Button>().expect("a button");
            actions.push(button.action_name().expect("an action").to_string());
            child = widget.next_sibling();
        }

        assert_eq!(
            actions,
            [
                "win.add-text",
                "win.add-image",
                "win.add-line",
                "win.add-rectangle",
                "win.add-ellipse",
                "win.add-triangle",
                "win.add-frame",
                "win.add-table",
                "win.add-barcode",
                "win.add-qr-code",
            ]
        );
    }
}
