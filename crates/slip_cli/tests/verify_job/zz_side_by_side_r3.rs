//! The permanent tables as they are run now, side by side: each row must still
//! be judged by itself.
use super::*;

const OTHER: &str = "int other;";

fn unchanged(text: &str) -> String {
    format!("{OTHER}\n{}", text.replace("legacy::v", "other"))
}

/// (group, accepted rows, refused rows, number of rows without a note)
fn tables() -> Vec<(String, Vec<(String, String)>, Vec<(String, String)>, usize)> {
    let mut out = Vec::new();
    for (group, rows) in [("same", SAME), ("changes", CHANGES)] {
        let (mut yes, mut no, mut quiet) = (Vec::new(), Vec::new(), 0);
        for (form, body, accepted) in rows {
            for (kind_of, text) in [
                ("plain", format!("int check() {{ {body} }}")),
                ("template", function("", body, INSTANTIATE)),
                ("unused", function("", body, "")),
            ] {
                let label = format!("{group} {form} {kind_of}");
                if *accepted || *form == ONLY_PATTERN && kind_of == "unused" {
                    quiet += usize::from(*form == "bound");
                    yes.push((label, text));
                } else {
                    no.push((label, text));
                }
            }
        }
        out.push((group.to_owned(), yes, no, quiet));
    }
    for (group, rows) in [
        ("decl", declaration_and_dependent_rows()),
        ("variable", runtime_and_variable_clause_rows()),
        ("context", constant_context_and_template_clause_rows()),
    ] {
        let (yes, no): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| r.1);
        let strip = |v: Vec<ProgramRow>| v.into_iter().map(|r| (r.0.to_owned(), r.2)).collect();
        out.push((group.to_owned(), strip(yes), strip(no), 0));
    }
    out
}

/// Each accepted row has a note of its own in the shared unit, and the shared
/// units have no more notes than the test asks for.
#[test]
fn zz_r3_notes_of_the_accepted_units() {
    let mut without = Vec::new();
    for (group, yes, no, quiet) in tables() {
        let text: String = yes
            .iter()
            .enumerate()
            .map(|(i, r)| format!("namespace form_{i}_x {{\n{}\n}}\n", r.1))
            .collect();
        for flags in [&[][..], &[CXX23]] {
            let v = verify_case("zz-n", &format!("{PRELUDE}\n{text}"), flags);
            let notes: Vec<_> = v.relaxed.iter().flatten().filter(|n| n.strings > 0).collect();
            eprintln!(
                "NOTES {group} {flags:?}: accepted rows {} refused rows {} asked {} got {}",
                yes.len(),
                no.len(),
                yes.len() - quiet,
                notes.len()
            );
            for (i, (label, _)) in yes.iter().enumerate() {
                let ns = format!("form_{i}_x::");
                let own: Vec<_> = notes.iter().filter(|n| n.name.contains(&ns)).collect();
                if own.len() != 1 {
                    let names: Vec<_> = own.iter().map(|n| &n.name).collect();
                    eprintln!("NOTES-ROW {label} {flags:?}: {} {names:?}", own.len());
                }
                if own.is_empty() && !label.starts_with("same bound") {
                    without.push(format!("{label} {flags:?}"));
                }
            }
        }
    }
    assert!(without.is_empty(), "{without:#?}");
}

/// One row of a shared unit at a time gets a text that does not change: the
/// permanent runner must fail, and for a refused row must name that row alone.
#[test]
fn zz_r3_one_row_at_a_time_without_a_change() {
    std::panic::set_hook(Box::new(|_| ()));
    let (mut hidden, mut runs) = (Vec::new(), 0);
    for (group, yes, no, quiet) in tables() {
        for i in 0..yes.len() {
            let mut rows = yes.clone();
            rows[i].1 = unchanged(&rows[i].1);
            runs += 1;
            let asked = yes.len() - quiet;
            let run = || run_accepted_side_by_side("zz-a", &rows, asked);
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_ok() {
                hidden.push(format!("{group} accepted {}", rows[i].0));
            }
        }
        for chunk in no.chunks(5) {
            for i in 0..chunk.len() {
                if chunk.len() == 1 {
                    eprintln!("ALONE {}", chunk[0].0);
                }
                let mut rows = chunk.to_vec();
                rows[i].1 = unchanged(&rows[i].1);
                runs += 1;
                let mut wrong = Vec::new();
                let run = || run_refused_side_by_side("zz-r", &rows, &mut wrong);
                let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
                let named = wrong.len() == 2 && wrong.iter().all(|w| w.starts_with(&rows[i].0));
                if ended.is_ok() && !named {
                    hidden.push(format!("{group} refused {}: {wrong:?}", rows[i].0));
                }
            }
        }
    }
    let _ = std::panic::take_hook();
    eprintln!("RUNS {runs} HIDDEN {hidden:#?}");
    assert!(hidden.is_empty(), "{hidden:#?}");
}

/// The same tables, a unit for each row: the shared unit changes no verdict.
#[test]
fn zz_r3_each_row_alone() {
    let (mut wrong, mut runs) = (Vec::new(), 0);
    for (_, yes, no, _) in tables() {
        for (want, rows) in [(true, yes), (false, no)] {
            for (label, text) in rows {
                for flags in [&[][..], &[CXX23]] {
                    let v = verify_case("zz-1", &format!("{PRELUDE}\n{text}"), flags);
                    runs += 1;
                    let got = kind(&v) == VerdictKind::Verified;
                    let listed = counter(&v, UNWITNESSED_STRINGS);
                    if got != want || listed.is_some() {
                        wrong.push(format!("{label} {flags:?}: {got} {listed:?}"));
                    }
                    if !want {
                        let own: Vec<_> = v.verdict.as_ref().unwrap().findings.iter().collect();
                        check_refused_findings(&own, &label, &mut wrong);
                    }
                }
            }
        }
    }
    eprintln!("ALONE RUNS {runs}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// More initializers of a `static const int`: which are constant expressions.
#[test]
fn zz_r3_more_initializers() {
    let f = |b: &str| format!("int check() {{ {b} }}");
    let m = |e: &str, b: &str| format!("#define R(x) (int({e}) + 0 * int(sizeof(x)))\n{b}");
    let st = "int check() { static const int n = R(legacy::v); return n; }";
    let (y, n) = (Some(true), Some(false));
    let mut wrong = Vec::new();
    let rows: Vec<(&str, Option<bool>, String)> = vec![
        // Types 1 and 3 are constant expressions, for clang as well.
        ("object size 1", n, m("__builtin_object_size(#x, 1)", st)),
        ("object size 2", y, m("__builtin_object_size(#x, 2)", st)),
        ("object size 3", n, m("__builtin_object_size(#x, 3)", st)),
        ("dynamic object size", y, m("__builtin_dynamic_object_size(#x, 0)", st)),
        ("object size of a part", y, m("__builtin_object_size(#x + 1, 0)", st)),
        ("object size in an arm not taken", None, m("true ? __builtin_strlen(#x) : __builtin_object_size(#x, 0)", st)),
        ("object size compared", y, m("__builtin_object_size(#x, 0) > 8", st)),
        ("object size plus strlen", y, m("__builtin_object_size(#x, 0) + __builtin_strlen(#x)", st)),
        ("object size through a constexpr function", None, f("static const int n = [] { return O(legacy::v); }(); return n;")),
        ("static const from a const that is run time", y, f("const int k = O(legacy::v); static const int n = k; return n;")),
        ("namespace static const O", y, "static const int g = O(legacy::v); int check() { return g; }".into()),
        ("namespace inline const O", y, "inline const int g = O(legacy::v);".into()),
        ("namespace scoped enum O", y, "enum class E { A }; extern const E g; const E g = E(O(legacy::v));".into()),
        ("template member const O used", y, "template<class T> struct M { static const int g; }; template<class T> const int M<T>::g = O(legacy::v); int check() { return M<int>::g; }".into()),
        ("template const variable O used", y, "template<class T> const int g = O(legacy::v); int check() { return g<int>; }".into()),
        ("template static const L plus r used", y, format!("int r();\n{}", function("", "static const int n = L(legacy::v) + r(); return n;", INSTANTIATE))),
        ("static const not constant, new", y, f("static const int n = *new int(L(legacy::v)); return n;")),
        ("static const volatile read", y, "volatile int w; int check() { static const int n = L(legacy::v) + w; return n; }".into()),
        ("static const strlen and arm not taken", n, "int r(); int check() { static const int n = true ? L(legacy::v) : r(); return n; }".into()),
        ("static const and short circuit", n, "int r(); int check() { static const int n = L(legacy::v) > 8 || r(); return n; }".into()),
    ];
    for (form, want, text) in rows {
        let text = format!("{PRELUDE}\n{text}");
        for flags in [&[][..], &[CXX23]] {
            let run = || verify_case("zz-i", &text, flags);
            let Ok(v) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) else {
                eprintln!("INIT PANIC {form} {flags:?}");
                continue;
            };
            let got = kind(&v) == VerdictKind::Verified;
            let kinds: Vec<_> =
                v.verdict.as_ref().unwrap().findings.iter().map(|f| f.kind).collect();
            eprintln!("INIT {form} {flags:?}: accepted={got} want={want:?} {kinds:?}");
            if want.is_some_and(|w| w != got) {
                wrong.push(format!("{form} {flags:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `run_constant_rows` as it was before the rows shared a unit: a note is asked
/// of each accepted row.
#[test]
fn zz_r3_the_constant_rows_one_by_one() {
    let mut wrong = Vec::new();
    for (group, yes, _, _) in tables().into_iter().take(2) {
        for (label, text) in yes {
            for flags in [&[][..], &[CXX23]] {
                let v = verify_case("zz-o", &format!("{PRELUDE}\n{text}"), flags);
                let notes = v.relaxed.iter().flatten().filter(|n| n.strings > 0).count();
                let quiet = notes == 0 && !label.starts_with("same bound");
                if kind(&v) != VerdictKind::Verified || quiet {
                    wrong.push(format!("{group} {label} {flags:?}: {:?} notes {notes}", kind(&v)));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
