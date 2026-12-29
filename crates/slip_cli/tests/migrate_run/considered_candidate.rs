//! A successful match that gains an edge on a candidate that is considered and
//! not selected (WP-936, `spec/landed/migrate/WP-908.md` §3).

use std::collections::BTreeSet;

use slip_model::verdict::FindingKind;

use super::changed_callee::{FOUND, sections_of};
use super::could_find_rows::{first_shard, judged};
use super::equal_undecided::{Case, ENGINE, compilers, value};
use super::wp463_ladders::rows;
use super::*;

/// A file of the program, which is kept where it can be read without this test.
macro_rules! file {
    ($name:literal) => {
        include_str!(concat!("../../../../docs/wp/WP-936/", $name))
    };
}

/// `spec/landed/migrate/WP-908.md` §3. A KNOWN LOSS that waits for a record of the
/// front end: the image is right and refused. `legacy::R` moves to `acme`, where a
/// forwarding `operator<<` is reached by the argument and dropped: `<<` selects the
/// member of `std::ostream` as before. The match of the printer's specialization
/// holds in both images and has one more delegation, to that template. It is
/// undecided in both, because it reads the signature of the printer's function,
/// whose own lookups are not all on record (`docs/wp/WP-936.md`), so nothing says
/// that what it found is the same.
#[test]
fn wp936_known_loss_a_considered_candidate_in_a_successful_substitution() {
    let dep = [("dep/b.h", file!("dep/b.h")), ("dep/print.h", file!("dep/print.h"))];
    let source = [("own.h", file!("source/own.h")), ("m.cpp", file!("source/main.cpp"))];
    let image = [("own.h", file!("image/own.h")), ("m.cpp", file!("image/main.cpp"))];
    for (before, after) in source.iter().zip(&image) {
        assert_eq!(before.1.replace("legacy", "acme"), after.1, "{}", before.0);
    }
    let case = Case::new("considered", &[&source[..], &dep].concat());
    for (i, compiler) in compilers().into_iter().enumerate() {
        let standard = if i == 0 { "gnu++23" } else { "c++17" };
        let ran = case.run(&compiler, standard, &[ENGINE, "--closed-world"]);

        // Refused. The reason is given only where the comparison said `equal`.
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert!(rows(&ran.summary, "emitted").is_empty(), "{}: {}", ran.at, ran.said);
        let [reader] = rows(&ran.summary, "unconfirmed") else {
            panic!("{}: {}", ran.at, ran.said)
        };
        let reason = get_str(reader, "reason").unwrap();
        assert!(reason.starts_with(&format!("{FOUND}1 row(s)")), "{}: {reason}", ran.at);
        assert_eq!(get_str(reader, "verify"), Some("unverified"), "{}", ran.at);
        assert_eq!(get_u64(reader, "held_movers"), Some(2), "{}", ran.at);
        assert_eq!(get_field(reader, "release"), Some(&Value::Null), "{}", ran.at);

        // For the one row, which differs in its delegations alone.
        let (counters, _) = judged(&ran, "/m.cpp");
        assert_eq!(counters.get("found_differs"), Some(&1), "{}: {counters:?}", ran.at);
        let differing = first_shard(&ran, "/m.cpp").differing_rows.unwrap();
        let [row] = &differing[..] else { panic!("{}: {differing:?}", ran.at) };
        assert_eq!(row.kind, FindingKind::DerivedIndeterminate, "{}", ran.at);
        let name = "bindings in the match of FindFirstPrinter<";
        assert!(row.name.starts_with(name), "{}: {}", ran.at, row.name);
        assert!(row.pre.is_some() && row.post.is_some(), "{}: {row:?}", ran.at);
        let edges = BTreeSet::from(["edges".to_owned()]);
        assert_eq!(sections_of(&ran, "/m.cpp", &row.key), edges, "{}", ran.at);

        // The image is right: 1 for the printer that streams, and 1 of `one`.
        let tree = ran.root.join("image");
        fs::create_dir_all(tree.join("dep")).unwrap();
        for (path, text) in image.iter().chain(&dep) {
            fs::write(tree.join(path), text).unwrap();
        }
        for tree in [&ran.root.join("src"), &tree] {
            assert_eq!(value(&compiler, standard, tree, "-O0"), 2, "{}", tree.display());
        }
    }
}
