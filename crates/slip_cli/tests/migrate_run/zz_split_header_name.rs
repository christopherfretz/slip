//! Probes for the malformed operand of `spec/landed/verify/WP-242.md` §2, and
//! for `slip units --diff` on a reader that a skipped include refuses.
use super::*;

/// `#include <GT` with `#define GT own/own.h>`: clang and g++ expand the
/// macro and read the owned header (7 before, 44 after). The front end's
/// record has the operand as malformed, so there is no row, no listing, and
/// the change is published, also under a `-D` where main withheld it in both
/// judged modes.
#[test]
fn zz_a_header_name_closed_by_a_macro_is_judged() {
    let off: &[&str] = &["-DDEP_USES_OWN=0"];
    let skipped = "#define GT own/own.h>\n#if DEP_USES_OWN\n#include <GT\n#endif\n";
    for flags in [[&[][..], &[][..]], [off, off]] {
        Program { flags, ..library(skipped) }.every("zz-split-name", &[], |what, did| {
            assert!(did.after.is_none(), "{what}: published, {:?}", (&did.before, &did.after));
            assert_eq!(named(&did.summary).len(), 1, "{what}: {}", did.text);
        });
    }
}

/// `slip units --fields --diff <order key>` on the reader that the skipped
/// include refuses: the replay walks without the policy of the stored walk,
/// so its TU digest differs and the command ends in an input error.
#[test]
fn zz_units_diff_replays_a_reader_that_a_skipped_include_refuses() {
    let root = test_root("zz-units-diff");
    let (src, store) = (root.join("src"), root.join("store"));
    let program = library(NAMES_OWNED);
    let own = [("code/own/own.h", OWN_H.to_owned()), ("code/own/own.cpp", OWN_CPP.to_owned())];
    for (file, text) in own.iter().chain(&program.files) {
        fs::create_dir_all(src.join(file).parent().unwrap()).unwrap();
        fs::write(src.join(file), text).unwrap();
    }
    let at = src.to_str().unwrap();
    let clang = oracle::oracle().as_command_word().to_str().unwrap();
    let entry = |f: &str| {
        format!(
            "{{\"directory\":\"{at}\",\"file\":\"{at}/{f}\",\"arguments\":[\"{clang}\",\
             \"-std=c++20\",\"-I{at}/code\",\"-I{at}\",\"-c\",\"{at}/{f}\"]}}"
        )
    };
    let db = root.join("cdb.json");
    fs::write(&db, format!("[{},{}]", entry("code/m.cpp"), entry("code/own/own.cpp"))).unwrap();
    let store = store.to_str().unwrap();
    let slip = |args: &[&str]| {
        let mut args = os(args);
        args.extend(os(&["--store", store]));
        run_slip_env(&args, None)
    };
    let word = |out: &str, key: &str| {
        let line = out.lines().find(|l| l.split_whitespace().next() == Some(key));
        line.unwrap_or_else(|| panic!("{key}: {out}")).split_whitespace().nth(1).unwrap().to_owned()
    };
    let plan = word(&slip(&["plan", "--db", db.to_str().unwrap()]).1, "plan");
    let (code, dep) = (format!("{at}/code"), format!("{at}/dep"));
    let map = ["map", "--plan", &plan, "--from", "legacy::size", "--to", "length"];
    let mapped = slip(&[&map[..], &["--owned", &code, "--readonly", &dep, "-j1"]].concat());
    assert_eq!(mapped.0, 0, "{mapped:?}");
    let edits = word(&slip(&["reduce", "--plan", &plan, "--round", "1"]).1, "edits");
    let check = slip(&["check", "--plan", &plan, "--round", "1", "--edits", &edits, "-j1"]);
    assert!(check.1.contains("skipped include \"own/own.h\""), "{check:?}");
    let units = slip(&["units", "--plan", &plan, "--only", "m.cpp", "--fields"]).1;
    let order = units.lines().find(|l| l.contains("\torder\t")).unwrap();
    let key = order.split('\t').nth(1).unwrap();
    let diff = ["units", "--plan", &plan, "--fields", "--diff", key, "--round", "1"];
    let diff = slip(&[&diff[..], &["--only", "m.cpp"]].concat());
    assert_eq!(diff.0, 0, "{diff:?}");
}
