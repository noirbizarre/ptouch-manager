//! Translation with Fluent. The catalogs of `i18n/` are embedded in the binary,
//! and `fl!` refuses at compile time a message or an argument that the English
//! one does not have.

use std::sync::LazyLock;

use i18n_embed::DesktopLanguageRequester;
use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed::unic_langid::LanguageIdentifier;
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Catalogs;

/// English until [`init`], which is what the tests show.
pub(crate) static LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader = fluent_language_loader!();
    select(&loader, &[]);
    loader
});

/// Follow the language of the environment: `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`
/// and `LANG`.
pub(crate) fn init() {
    select(&LOADER, &DesktopLanguageRequester::requested_languages());
}

/// Take the catalog of the first requested language that has one, over the
/// English one.
fn select(loader: &FluentLanguageLoader, requested: &[LanguageIdentifier]) {
    // Failing only means that no translation shows, which is no reason to stop.
    let _ = i18n_embed::select(loader, &Catalogs, requested);
    // The marks around each value show as boxes in a terminal.
    loader.set_use_isolating(false);
}

/// The message of this identifier, with its arguments.
macro_rules! fl {
    ($($message:tt)*) => {
        i18n_embed_fl::fl!($crate::i18n::LOADER, $($message)*)
    };
}

pub(crate) use fl;

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
    use rstest::rstest;

    use super::*;

    /// The messages of a catalog, each with the names of its arguments.
    fn messages(catalog: &str) -> BTreeMap<String, BTreeSet<String>> {
        let file = Catalogs::get(catalog).unwrap();
        let source = std::str::from_utf8(&file.data).unwrap();
        let resource = fluent_syntax::parser::parse(source)
            .unwrap_or_else(|(_, errors)| panic!("{catalog} is malformed: {errors:?}"));
        resource
            .body
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Message(message) => {
                    let mut names = BTreeSet::new();
                    arguments(&message.value.unwrap(), &mut names);
                    Some((message.id.name.to_owned(), names))
                }
                _ => None,
            })
            .collect()
    }

    fn arguments(pattern: &Pattern<&str>, names: &mut BTreeSet<String>) {
        for element in &pattern.elements {
            let PatternElement::Placeable { expression } = element else {
                continue;
            };
            let value = match expression {
                Expression::Inline(value) => value,
                Expression::Select { selector, variants } => {
                    for variant in variants {
                        arguments(&variant.value, names);
                    }
                    selector
                }
            };
            if let InlineExpression::VariableReference { id } = value {
                names.insert(id.name.to_owned());
            }
        }
    }

    #[test]
    fn every_catalog_has_the_messages_and_arguments_of_english() {
        let english = messages("en/ptouch_manager.ftl");
        for catalog in Catalogs::iter() {
            assert_eq!(messages(&catalog), english, "{catalog}");
        }
    }

    #[rstest]
    #[case::french("fr-FR", "Imprimante", "2 étiquettes imprimées")]
    #[case::untranslated("eo", "Printer", "2 labels printed")]
    fn the_requested_language_is_followed(
        #[case] language: &str,
        #[case] printer: &str,
        #[case] printed: &str,
    ) {
        // A loader of its own, so that no other test changes language.
        let loader = fluent_language_loader!();

        select(&loader, &[language.parse().unwrap()]);

        assert_eq!(i18n_embed_fl::fl!(loader, "printer"), printer);
        assert_eq!(
            i18n_embed_fl::fl!(loader, "copies-label-printed", copies = 2),
            printed
        );
    }
}
