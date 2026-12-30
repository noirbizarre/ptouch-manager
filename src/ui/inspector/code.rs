//! The type, content and settings of the selected barcode or two-dimensional
//! code. What is wrong with them is listed with the problems of the label.

use crate::i18n::fl;
use adw::glib;
use adw::prelude::*;

use super::{Guard, combo, show_choice};
use crate::document::{Content, Correction, Symbology};
use crate::editor::{CodeField, Editor};
use crate::ui::store::Store;

/// In the order of the choices shown.
const CORRECTIONS: [Correction; 4] = [
    Correction::Low,
    Correction::Medium,
    Correction::Quartile,
    Correction::High,
];

// Most widgets are only used by the tests outside this module.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct Group {
    pub(crate) group: adw::PreferencesGroup,
    pub(crate) symbology: adw::ComboRow,
    pub(crate) data: adw::EntryRow,
    pub(crate) quiet_zone: adw::SwitchRow,
    pub(crate) caption: adw::SwitchRow,
    pub(crate) check_digit: adw::SwitchRow,
    pub(crate) bearer_bars: adw::SwitchRow,
    pub(crate) correction: adw::ComboRow,
}

pub(super) fn build(editor: &Store<Editor>) -> Group {
    let group = adw::PreferencesGroup::new();
    let names: Vec<_> = Symbology::ALL.iter().map(|kind| name(*kind)).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let symbology = combo(&fl!("type"), &names);
    let data = adw::EntryRow::builder().title(fl!("content")).build();
    let quiet_zone = switch(&fl!("blank-zone"));
    quiet_zone.set_subtitle(&fl!("helps-scanners-but-makes-the-code-smaller"));
    let caption = switch(&fl!("text-under-the-bars"));
    let check_digit = switch(&fl!("check-digit"));
    let bearer_bars = switch(&fl!("bars-above-and-below"));
    let correction = combo(
        &fl!("error-correction"),
        &[
            &fl!("error-correction-low"),
            &fl!("error-correction-medium"),
            &fl!("error-correction-quartile"),
            &fl!("error-correction-high"),
        ],
    );
    group.add(&symbology);
    group.add(&data);
    group.add(&caption);
    group.add(&check_digit);
    group.add(&bearer_bars);
    group.add(&correction);
    group.add(&quiet_zone);

    let guard = Guard::default();
    let set = {
        let (editor, guard) = (editor.clone(), guard.clone());
        move |field: CodeField| {
            if !guard.showing() {
                editor.update(|editor| editor.set_code(field));
            }
        }
    };
    symbology.connect_selected_notify(glib::clone!(
        #[strong]
        set,
        move |row| {
            if let Some(kind) = Symbology::ALL.get(row.selected() as usize) {
                set(CodeField::Symbology(*kind));
            }
        }
    ));
    data.connect_changed(glib::clone!(
        #[strong]
        set,
        move |row| set(CodeField::Data(row.text().into()))
    ));
    quiet_zone.connect_active_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(CodeField::QuietZone(row.is_active()))
    ));
    caption.connect_active_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(CodeField::Caption(row.is_active()))
    ));
    check_digit.connect_active_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(CodeField::CheckDigit(row.is_active()))
    ));
    bearer_bars.connect_active_notify(glib::clone!(
        #[strong]
        set,
        move |row| set(CodeField::BearerBars(row.is_active()))
    ));
    correction.connect_selected_notify(move |row| {
        if let Some(level) = CORRECTIONS.get(row.selected() as usize) {
            set(CodeField::Correction(*level));
        }
    });

    editor.subscribe(glib::clone!(
        #[weak]
        group,
        #[weak]
        symbology,
        #[weak]
        data,
        #[weak]
        quiet_zone,
        #[weak]
        caption,
        #[weak]
        check_digit,
        #[weak]
        bearer_bars,
        #[weak]
        correction,
        move |editor| {
            let code = editor.selected().and_then(|object| match &object.content {
                Content::Code(code) => Some(code),
                _ => None,
            });
            group.set_visible(code.is_some());
            let Some(code) = code else { return };
            group.set_title(&if code.symbology.two_dimensional() {
                fl!("two-dimensional-code")
            } else {
                fl!("barcode")
            });
            caption.set_visible(!code.symbology.two_dimensional());
            check_digit.set_visible(code.symbology == Symbology::Code39);
            bearer_bars.set_visible(code.symbology == Symbology::Itf);
            correction.set_visible(code.symbology == Symbology::QrCode);
            guard.show(|| {
                let index = Symbology::ALL
                    .iter()
                    .position(|kind| *kind == code.symbology);
                show_choice(&symbology, index.unwrap_or(0) as u32);
                // Only what differs: typing keeps its cursor.
                if data.text() != code.data.as_str() {
                    data.set_text(&code.data);
                }
                quiet_zone.set_active(code.quiet_zone);
                caption.set_active(code.caption);
                check_digit.set_active(code.check_digit);
                bearer_bars.set_active(code.bearer_bars);
                let index = CORRECTIONS
                    .iter()
                    .position(|level| *level == code.correction);
                show_choice(&correction, index.unwrap_or(0) as u32);
            });
        }
    ));

    Group {
        group,
        symbology,
        data,
        quiet_zone,
        caption,
        check_digit,
        bearer_bars,
        correction,
    }
}

fn switch(title: &str) -> adw::SwitchRow {
    adw::SwitchRow::builder().title(title).build()
}

pub(crate) fn name(symbology: Symbology) -> String {
    match symbology {
        Symbology::QrCode => fl!("qr-code"),
        Symbology::DataMatrix => "Data Matrix".into(),
        Symbology::Code128 => "Code 128".into(),
        Symbology::Code39 => "Code 39".into(),
        Symbology::Code93 => "Code 93".into(),
        Symbology::Ean13 => "EAN-13".into(),
        Symbology::Ean8 => "EAN-8".into(),
        Symbology::UpcA => "UPC-A".into(),
        Symbology::Itf => fl!("itf-2-of-5"),
        Symbology::Codabar => "Codabar".into(),
    }
}
