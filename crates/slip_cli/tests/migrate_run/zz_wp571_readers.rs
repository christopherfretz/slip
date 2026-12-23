//! Probes for WP-571, third round. Both tests fail at the head they were
//! written against.
use super::wp571_split::{LADDERS, migrate};
use super::*;

const MAIN: &str = "namespace legacy { int moves() { return 5; } }\n\
                    int main() { return legacy::moves(); }\n";
/// What `<compare>` of libstdc++ and of libc++ does at C++20.
const USING_ENUM: &str = "enum class E { a, b };\n\
                          template <class T> int item(T) { using enum E; return int(a); }\n";

/// A reader that uses nothing of the migration, and a right image. Ordinary
/// mode publishes it. With ladders every C++20 file that includes `<vector>`
/// or `<string>` holds it back, since verify has no account of a
/// `using enum` in a function template.
#[test]
fn wp571_probe_a_standard_header_must_not_hold_back_the_image() {
    for (name, text) in [
        ("vector", "#include <vector>\nint other() { return 1; }\n"),
        ("string", "#include <string>\nint other() { return 1; }\n"),
        ("using-enum", USING_ENUM),
    ] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
            let tag = format!("wp571-probe-{name}-{mode}");
            let run = migrate(&tag, MAIN, &[("b.cpp", text)], "", options, None);
            assert_eq!((run.stop(), run.code), ("refusal_free", 5), "{tag}");
            assert!(run.patch.contains("+namespace acme { int moves()"), "{tag}: {}", run.patch);
        }
    }
}

/// A run that publishes nothing for one reader has to say which one. The
/// place is free: the last round, or a list of its own.
#[test]
fn wp571_probe_a_withheld_run_names_the_reader() {
    let other = "#include <vector>\nint other() { return 1; }\n";
    let extra = [("b.cpp", other), ("c.cpp", "int third() { return 1; }\n")];
    let run = migrate("wp571-probe-names", MAIN, &extra, "", LADDERS, None);
    if run.stop() != "reader_not_accepted" {
        return;
    }
    let Value::Object(fields) = &run.summary else { panic!("{:?}", run.summary) };
    // `units` lists every reader, accepted or not.
    let named = fields.iter().filter(|(key, _)| key.as_str() != "units");
    let named: Vec<_> = named.filter(|(_, v)| format!("{v:?}").contains("b.cpp")).collect();
    assert!(!named.is_empty(), "no field names b.cpp: {:?}", run.summary);
}
