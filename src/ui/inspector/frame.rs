//! The style and sizes of the selected frame.

use crate::i18n::fl;
use adw::glib;
use adw::gtk;
use adw::prelude::*;
use ptouch_render::bitmap::LabelBitmap;

use super::{Guard, combo, show_choice, show_length, spin};
use crate::document::{Color, Content, Document, Frame, FrameKind, Length};
use crate::editor::{Editor, FrameField};
use crate::ui::canvas::texture;
use crate::ui::store::Store;

/// The size of the drawing of each style, in the list.
const SAMPLE: (Length, Length) = (Length::from_um(16_000), Length::from_um(8_000));
const SAMPLE_DPI: u16 = 180;
/// The paper left around it, so that its outer line does not touch a dark theme.
const SAMPLE_MARGIN: u32 = 8;

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) style: adw::ComboRow,
    pub(crate) thickness: adw::SpinRow,
    pub(crate) corner: adw::SpinRow,
    pub(crate) background: adw::ComboRow,
    pub(crate) follow: adw::SwitchRow,
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let group = adw::PreferencesGroup::builder().title(fl!("frame")).build();
    let names: Vec<_> = FrameKind::ALL.iter().map(|kind| name(*kind)).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let style = combo(&fl!("style"), &names);
    style.set_factory(Some(&samples()));
    // The same limits as what can be drawn, within reason for a label.
    let thickness = spin(&fl!("thickness-mm"), 0.1, 20.0, 0.1, 1);
    let corner = spin(&fl!("corners-mm"), 0.5, 20.0, 0.5, 1);
    let background = combo(
        &fl!("background"),
        &[&fl!("background-none"), &fl!("background-white")],
    );
    let follow = adw::SwitchRow::builder()
        .title(fl!("follow-the-label"))
        .subtitle(fl!("stay-inside-the-margins-as-the-label"))
        .build();
    group.add(&style);
    group.add(&thickness);
    group.add(&corner);
    group.add(&background);
    group.add(&follow);

    let guard = Guard::default();
    let set = {
        let (editor, guard) = (editor.clone(), guard.clone());
        move |field: FrameField| {
            if !guard.showing() {
                editor.update(|editor| editor.set_frame(field));
            }
        }
    };
    style.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            if let Some(kind) = FrameKind::ALL.get(row.selected() as usize) {
                set(FrameField::Style(*kind));
            }
        }
    ));
    thickness.connect_value_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(FrameField::Thickness(Length::from_mm(row.value())))
    ));
    corner.connect_value_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(FrameField::Corner(Length::from_mm(row.value())))
    ));
    background.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(FrameField::White(row.selected() == 1))
    ));
    follow.connect_active_notify(move |row| set(FrameField::Follow(row.is_active())));

    editor.subscribe(glib::clone!(
        #[weak]
        group,
        #[weak]
        style,
        #[weak]
        thickness,
        #[weak]
        corner,
        #[weak]
        background,
        #[weak]
        follow,
        move |editor| {
            let frame = editor.selected().and_then(|object| match object.content {
                Content::Frame(frame) => Some(frame),
                _ => None,
            });
            group.set_visible(frame.is_some());
            let Some(frame) = frame else { return };
            corner.set_visible(frame.style.has_corners());
            guard.show(|| {
                let index = FrameKind::ALL.iter().position(|kind| *kind == frame.style);
                show_choice(&style, index.unwrap_or(0) as u32);
                show_length(&thickness, frame.thickness);
                show_length(&corner, frame.corner);
                show_choice(&background, u32::from(frame.white));
                follow.set_active(frame.follow);
            });
        }
    ));

    Group {
        group,
        style,
        thickness,
        corner,
        background,
        follow,
    }
}

fn name(kind: FrameKind) -> String {
    match kind {
        FrameKind::Simple => fl!("simple"),
        FrameKind::Double => fl!("double"),
        FrameKind::ThickThin => fl!("thick-and-thin"),
        FrameKind::Rounded => fl!("rounded"),
        FrameKind::Chamfered => fl!("chamfered"),
        FrameKind::Notched => fl!("notched"),
        FrameKind::Brackets => fl!("brackets"),
        FrameKind::Stitched => fl!("stitched"),
        FrameKind::CornerStars => fl!("corner-stars"),
        FrameKind::CornerDiamonds => fl!("corner-diamonds"),
        FrameKind::CornerScrolls => fl!("corner-scrolls"),
        FrameKind::PearlBorder => fl!("pearl-border"),
        FrameKind::Scalloped => fl!("scalloped"),
        FrameKind::Badge => fl!("badge"),
    }
}

/// The drawing of a style, black on white whatever the theme.
fn sample(kind: FrameKind) -> Option<adw::gdk::Texture> {
    let frame = Frame {
        style: kind,
        thickness: Length::from_um(400),
        corner: Length::from_um(2_000),
        white: false,
        follow: false,
    };
    let ink = Document::frame_sample(frame, SAMPLE.0, SAMPLE.1, SAMPLE_DPI)?;
    let (width, height) = (
        ink.width() + 2 * SAMPLE_MARGIN,
        ink.height() + 2 * SAMPLE_MARGIN,
    );
    let mut drawing = LabelBitmap::new(width, height);
    let mut paper = LabelBitmap::new(width, height);
    for y in 0..height {
        for x in 0..width {
            paper.set_pixel(x, y, true);
        }
    }
    for y in 0..ink.height() {
        for x in 0..ink.width() {
            drawing.set_pixel(x + SAMPLE_MARGIN, y + SAMPLE_MARGIN, ink.get_pixel(x, y));
        }
    }
    let white = Color {
        red: 255,
        green: 255,
        blue: 255,
    };
    Some(texture(&drawing, Some((&paper, white))))
}

/// Each style is shown as its drawing followed by its name.
fn samples() -> gtk::SignalListItemFactory {
    let drawings: Vec<_> = FrameKind::ALL.iter().map(|kind| sample(*kind)).collect();
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let drawing = gtk::Picture::new();
        drawing.set_size_request(56, 32);
        drawing.set_can_shrink(true);
        drawing.set_valign(gtk::Align::Center);
        row.append(&drawing);
        row.append(&gtk::Label::new(None));
        item.set_child(Some(&row));
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(row) = item.child().and_downcast::<gtk::Box>() else {
            return;
        };
        let text = item.item().and_downcast::<gtk::StringObject>();
        let drawing = row.first_child().and_downcast::<gtk::Picture>();
        let label = row.last_child().and_downcast::<gtk::Label>();
        let (Some(text), Some(drawing), Some(label)) = (text, drawing, label) else {
            return;
        };
        label.set_label(&text.string());
        let chosen = FrameKind::ALL
            .iter()
            .position(|kind| name(*kind) == text.string());
        drawing.set_paintable(chosen.and_then(|index| drawings[index].as_ref()));
    });
    factory
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gtk::test]
    fn every_style_has_a_drawing_and_a_name_of_its_own() {
        let mut names: Vec<_> = FrameKind::ALL.iter().map(|kind| name(*kind)).collect();
        assert!(FrameKind::ALL.iter().all(|kind| sample(*kind).is_some()));

        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), FrameKind::ALL.len());
    }
}
