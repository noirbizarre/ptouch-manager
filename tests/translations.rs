//! Every text the user reads comes from a catalog.
//!
//! A source scan, as for the module boundaries: a text left unmarked compiles,
//! and only shows as English in the middle of a translated window.

use std::path::{Path, PathBuf};

/// Written the same in every language: names, shortcuts and font samples.
const UNTRANSLATED: &[&str] = &[
    "P-Touch Manager",
    "Axel Haustant",
    "PtmCanvas",
    "KP_Delete",
    "Sans",
    "Ag",
    "Data Matrix",
    "Code 128",
    "Code 39",
    "Code 93",
    "EAN-13",
    "EAN-8",
    "UPC-A",
    "Codabar",
    "Ctrl+-",
    "Ctrl+0",
    "Ctrl++",
    "180 × 360 dpi",
];

/// The name of a key, which is also a word of the interface elsewhere: allowed
/// in that file only.
const KEYS: (&str, &str) = ("ui/mod.rs", "Delete");

/// The code of each source file, without its tests.
fn sources(dir: &str) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                folders.push(path);
            } else if name != "tests.rs" && name != "test_support.rs" {
                let mut source = std::fs::read_to_string(&path).unwrap();
                for module in ["mod tests {", "pub(super) mod tests {"] {
                    if let Some(start) = source.find(&format!("#[cfg(test)]\n{module}")) {
                        source.truncate(start);
                    }
                }
                found.push((path, source));
            }
        }
    }
    found
}

/// The string literals of `source`, each with the code before it.
fn literals(source: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut before = String::new();
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|c| *c != '\n').is_some() {},
            // So that a quote as a character does not open a string.
            '\'' if chars.peek() == Some(&'"') => {
                chars.next();
                chars.next();
            }
            '"' => {
                let mut literal = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => literal.extend(chars.next()),
                        c => literal.push(c),
                    }
                }
                found.push((before.clone(), literal.clone()));
                before.push('"');
                before.push_str(&literal);
                before.push('"');
            }
            c if c.is_whitespace() => {}
            c => before.push(c),
        }
    }
    found
}

/// Whether a literal reads like a text: words, capitalized, or with a mnemonic.
fn reads_like_text(literal: &str) -> bool {
    // The `{name}` holes are not words.
    let mut words = String::new();
    let mut in_hole = false;
    for c in literal.chars() {
        match c {
            '{' => in_hole = true,
            '}' => in_hole = false,
            c if !in_hole => words.push(c),
            _ => {}
        }
    }
    let letters = words.chars().filter(|c| c.is_alphabetic()).count();
    letters > 1
        && (words.starts_with(|c: char| c.is_uppercase() || c == '_') || words.contains(' '))
}

#[test]
fn the_texts_of_the_interface_are_marked_for_translation() {
    let unmarked: Vec<_> = sources("src/ui")
        .into_iter()
        .flat_map(|(path, source)| {
            let key = path.ends_with(KEYS.0).then_some(KEYS.1);
            literals(&source)
                .into_iter()
                .filter(move |(before, literal)| {
                    reads_like_text(literal)
                        && !UNTRANSLATED.contains(&literal.as_str())
                        && key != Some(literal.as_str())
                        // Style sheets.
                        && !literal.starts_with("textview")
                        // Only a crash shows it, or it names a variable.
                        && !before.ends_with("expect(")
                        && !before.ends_with("env!(")
                })
                .map(move |(_, literal)| format!("{}: {literal:?}", path.display()))
        })
        .collect();

    assert!(
        unmarked.is_empty(),
        "not taken from a catalog: {unmarked:#?}"
    );
}

#[test]
fn the_texts_of_the_errors_are_marked_for_translation() {
    let unmarked: Vec<_> = sources("src")
        .into_iter()
        .flat_map(|(path, source)| {
            literals(&source)
                .into_iter()
                .filter(|(before, literal)| {
                    (before.ends_with("#[error(") || before.ends_with("help("))
                        && !matches!(literal.as_str(), "{}" | "{help}")
                })
                .map(move |(_, literal)| format!("{}: {literal:?}", path.display()))
        })
        .collect();

    assert!(
        unmarked.is_empty(),
        "not taken from a catalog: {unmarked:#?}"
    );
}
