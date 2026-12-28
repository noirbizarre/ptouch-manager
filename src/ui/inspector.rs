//! The properties inspector: the settings of the label and the printer state.

use adw::prelude::*;

pub(super) fn build() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    page.add(&group("Label", "Size", "Not defined yet"));
    // "Detection is not available" rather than "no printer detected": a printer
    // may well be plugged in, nothing looks for it yet.
    page.add(&group(
        "Printer",
        "No printer",
        "Printer detection is not available yet",
    ));
    page
}

fn group(title: &str, row_title: &str, subtitle: &str) -> adw::PreferencesGroup {
    let row = adw::ActionRow::builder()
        .title(row_title)
        .subtitle(subtitle)
        .build();
    let group = adw::PreferencesGroup::builder().title(title).build();
    group.add(&row);
    group
}
