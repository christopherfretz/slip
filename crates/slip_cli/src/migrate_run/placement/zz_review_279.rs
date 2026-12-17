//! Review probe (PR 279): a cut that binds two physical files (a split cut's
//! opening and split point) is released by the cut-file clause only when an
//! observer reads NEITHER file. An observer that reads one of them still sees
//! the edit there and must veto the waived arm it activates.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::observed_arms::{Arm, ArmKind};
use slip_kiln::placement_checks::Check;
use slip_model::{Digest, FileRef, Observer};

use super::{Evidence, Report};

fn observer(tag: u8) -> Observer {
    Observer {
        id: Digest([tag; 32]),
        command: slip_model::Command {
            directory: b"/src".to_vec(),
            argv: vec![b"clang++".to_vec()],
            env: Vec::new(),
        },
        language: slip_model::Language::Cxx,
        main: FileRef {
            path: format!("/src/u{tag}.cpp").into_bytes(),
            size: 0,
            content: Digest([tag; 32]),
        },
        cost_hint: 0,
        origins: Vec::new(),
    }
}

#[test]
fn zz_two_file_cut_is_vetoed_by_a_reader_of_either_file() {
    let discoverer = observer(1);
    let partial_reader = observer(2);
    let observers = [discoverer.clone(), partial_reader.clone()];
    let arm = Arm {
        file: "/src/cfg.h".to_owned(),
        content: Digest([1; 32]),
        chain: 0,
        arm: 0,
        lo: 0,
        hi: 10,
        kind: ArmKind::Explicit,
        text: "#ifdef ARM".to_owned(),
    };
    let cut = Digest([0x77; 32]);
    let files = BTreeSet::from(["/src/open.h".to_owned(), "/src/body.def".to_owned()]);

    let mut discovered = BTreeMap::new();
    let mut ev = Evidence::default();
    ev.checks.insert(
        cut,
        Check {
            names: BTreeSet::new(),
            paste_names: BTreeSet::new(),
            arms: BTreeSet::from([arm.clone()]),
            files: files.clone(),
            incomplete: false,
        },
    );
    discovered.insert(discoverer.id, ev);
    discovered.insert(partial_reader.id, Evidence::default());

    let mut checked = BTreeMap::new();
    let mut c1 = Evidence::default();
    c1.inactive.insert(arm.clone());
    checked.insert(discoverer.id, c1);
    // The second command reads body.def (the split point's file) but not
    // open.h, and activates the waived arm.
    let mut c2 = Evidence::default();
    c2.absent_files.insert("/src/open.h".to_owned());
    checked.insert(partial_reader.id, c2);

    let empty = BTreeSet::new();
    let mut report = Report::new(true, true);
    let closed = report.close_arms(&discovered, &checked, &observers, &empty, &empty);
    assert!(closed.is_empty(), "a reader of one cut file must veto: {closed:?}");

    // Control: it reads neither file -> released.
    checked.get_mut(&partial_reader.id).unwrap().absent_files.insert("/src/body.def".to_owned());
    let mut report = Report::new(true, true);
    let closed = report.close_arms(&discovered, &checked, &observers, &empty, &empty);
    assert_eq!(closed.get(&cut), Some(&BTreeSet::from([arm])));
}
