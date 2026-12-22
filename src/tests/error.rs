use alloc::string::ToString;

use crate::{Code, Error, Label, Sources, Span};

// The names are part of the language: suite files and other
// implementations match on them.
#[test]
fn codes_use_the_spec_names() {
    let names = [
        (Code::Encoding, "encoding"),
        (Code::Syntax, "syntax"),
        (Code::BadEscape, "bad-escape"),
        (Code::BadUnit, "bad-unit"),
        (Code::OutOfRange, "out-of-range"),
        (Code::DuplicateKey, "duplicate-key"),
        (Code::MixedLabels, "mixed-labels"),
        (Code::MixedList, "mixed-list"),
        (Code::AppendNotList, "append-not-list"),
        (Code::ShapeChange, "shape-change"),
        (Code::BadVersion, "bad-version"),
        (Code::UnknownDirective, "unknown-directive"),
        (Code::IncludeMissing, "include-missing"),
        (Code::IncludeCycle, "include-cycle"),
        (Code::IncludeTwice, "include-twice"),
        (Code::IncludeDenied, "include-denied"),
        (Code::Limit, "limit"),
        (Code::BadValue, "bad-value"),
        (Code::MissingKey, "missing-key"),
        (Code::UnknownKey, "unknown-key"),
    ];
    for (code, name) in names {
        assert_eq!(code.to_string(), name);
    }
}

#[test]
fn one_line_form_names_file_position_and_code() {
    let mut sources = Sources::new();
    let file = sources.add("stasis.kugi", ":: version 1\ndpms { }\ndpms { }\n");
    let error = Error::new(
        Code::DuplicateKey,
        "dpms is defined twice",
        Label::new(Span::new(file, 22, 26)),
    );
    assert_eq!(
        error.line(&sources).to_string(),
        "stasis.kugi:3:1: error[duplicate-key]: dpms is defined twice",
    );
}
