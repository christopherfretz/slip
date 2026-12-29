//! Review probes for WP-971.
use std::os::unix::fs::PermissionsExt;

use super::*;

fn state(ended: &Ended) -> String {
    let kinds: Vec<String> = ended.conflicts.as_ref().map_or_else(Vec::new, |list| {
        rows(list, "items").iter().map(|item| what(item).join("/")).collect()
    });
    format!(
        "exit {} patch {} reading_only {:?} by_digest {:?} kinds {:?}",
        ended.code,
        !ended.ran.patch.is_empty(),
        ended.count("front_end_reading_only"),
        ended.count("decided_by_digest"),
        kinds
    )
}

/// Spec WP-953 section 3: a reader that verify accepts, released by
/// `--allow-not-compiled`, "is counted in `front_end_reading_only`".
#[test]
fn zz_wp971_a_released_reader_the_digest_calls_different_is_counted() {
    let case = program("zz-counted", UNNAMED);
    let off = not_compiled("zz-counted-off", &case, &[]);
    let first = not_compiled("zz-counted-first", &case, &[&FIRST[..], &[CROSS]].concat());
    println!("off:   {}", state(&off));
    println!("first: {}", state(&first));
    println!("table accepted/different {}", first.table("accepted", "different"));
    assert_eq!(first.code, 4, "{}", first.out);
    assert_eq!(first.count("front_end_reading_only"), Some(1), "{}", first.out);
}

/// Spec WP-953 section 3: "A command that is not compiled confirms nobody: its
/// reader ends as it would without the digest."
#[test]
fn zz_wp971_only_ends_as_without_the_digest_for_a_command_not_compiled() {
    let case = program("zz-asoff", UNNAMED);
    let off = not_compiled("zz-asoff-off", &case, &[]);
    let only = not_compiled("zz-asoff-only", &case, &[&ONLY[..], &[CROSS]].concat());
    println!("off:  {}", state(&off));
    println!("only: {}", state(&only));
    assert_eq!(only.code, off.code, "{}", only.out);
}

fn script(tools: &Path, body: &str) -> String {
    let program = tools.join("clang++-19");
    let clang = clang().path.display().to_string();
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *--version*) exec {clang} \"$@\";; esac\nCLANG={clang}\n{body}\n"
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program.display().to_string()
}

const IMAGE: &str = "image=; for w; do case $w in *.cpp) grep -q 'namespace acme' \"$w\" && image=1;; esac; done";

/// A compiler that no run can rely on: under the cross-check nothing is
/// published for a reader that a run without a digest refuses.
#[test]
fn zz_wp971_wrappers_that_confirm_nothing() {
    let undecided = format!("static_assert([] {{ return 4; }}() == 4);\n{CALL}");
    let wrappers = [
        ("mute", "exit 0".to_owned()),
        ("image-fails", format!("{IMAGE}\n[ -n \"$image\" ] && case \"$*\" in *' -S '*) exit 1;; esac\nexec $CLANG \"$@\"")),
        ("image-mute", format!("{IMAGE}\n[ -n \"$image\" ] && case \"$*\" in *' -S '*) exit 0;; esac\nexec $CLANG \"$@\"")),
        ("source-fails", format!("{IMAGE}\n[ -z \"$image\" ] && case \"$*\" in *' -S '*) exit 1;; esac\nexec $CLANG \"$@\"")),
        ("image-other", format!("{IMAGE}\n[ -n \"$image\" ] && set -- -Dreturn='return 1+' \"$@\"\nexec $CLANG \"$@\"")),
    ];
    let mut wrong = Vec::new();
    for (program_tag, main) in [("undecided", undecided.as_str()), ("accepted", CALL)] {
        for (name, body) in &wrappers {
            let mut ends = Vec::new();
            for (mode, how) in [("off", &[][..]), ("first", &FIRST[..]), ("only", &ONLY[..])] {
                let tag = format!("zz-w-{program_tag}-{name}-{mode}");
                let case = program(&tag, main);
                let cross = if mode == "off" { &[][..] } else { &[CROSS][..] };
                let ended = run_by(&tag, &case, |t| script(t, body), &[how, cross].concat());
                println!("{program_tag} {name} {mode}: {}", state(&ended));
                ends.push((mode, ended.ran.patch.is_empty()));
            }
            if ends[0].1 && (!ends[1].1 || !ends[2].1) {
                wrong.push(format!("{program_tag} {name}: {ends:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A command that the front end does not take, which reads a changed file.
#[test]
fn zz_wp971_a_command_of_another_language_holds_under_the_cross_check() {
    let files = [
        ("m.cpp", "#include \"h.h\"\nint main() { return legacy::g() - 7; }\n"),
        ("h.h", "#ifndef __ASSEMBLER__\nnamespace legacy { inline int g() { return 7; } }\n#endif\n"),
        ("low.S", "#include \"h.h\"\n"),
    ];
    let case = Case::new("zz-asm", &files);
    let clang = clang().path.display().to_string();
    let mut ends = Vec::new();
    for (mode, how) in [("off", &[][..]), ("first", &FIRST[..]), ("only", &ONLY[..])] {
        let cross = if mode == "off" { &[][..] } else { &[CROSS][..] };
        let rounds = test_root(&format!("zz-asm-rounds-{mode}"));
        let dir = rounds.join("r");
        let options = [&JUDGED[..], how, cross, &["--rounds-dir", dir.to_str().unwrap()]].concat();
        let more: &[&[&str]] = &[&[&clang, "-c", "low.S"]];
        let (code, out, ran) =
            case.run_beside(&super::super::emitted_images::clang(), STANDARD, &options, "\"-c\"", more);
        println!("{mode}: exit {code} patch {:?}\n{out}", ran.patch);
        ends.push((mode, code, ran.patch));
    }
    assert_eq!(ends[1].1, ends[0].1);
    assert_eq!(ends[2].1, ends[0].1);
}

/// Spec WP-953 section 3: "If it refuses one that was accepted, the run ends
/// with exit code 1 and publishes nothing."
#[test]
fn zz_wp971_a_refused_accepted_reader_publishes_nothing() {
    let main = "#ifndef VALUE
#define VALUE 7
#endif
namespace legacy { inline int g() { return VALUE; } }
namespace legacy { inline int k() { return 1; } }
int main() { return legacy::g() + legacy::k() - 8; }\n";
    let case = program("zz-partial", main);
    let body = "v=; for w; do case $w in *.cpp) grep -q 'acme::g()' \"$w\" && v=-DVALUE=8;; esac; done\nexec $CLANG $v \"$@\"";
    let ended = run_by("zz-partial", &case, |t| script(t, body), &[&FIRST[..], &[CROSS]].concat());
    println!("{}\n{}\n{}", state(&ended), ended.ran.patch, ended.out);
    assert_eq!((ended.code, &*ended.ran.patch), (1, ""));
}
