//! A request for several renames: `TRFM` version 5, what no request may
//! have, and the lines of `slip rename --renames`
//! (`spec/landed/edits/WP-1005.md`). Work package WP-1005.

use slip_model::container::{Reader, Writer};
use slip_model::formats::{dump, undump};
use slip_model::json::parse;
use slip_model::migrate::rename_lines;
use slip_model::transform::{
    BatchClash, Dependent, Ownership, Rename, TargetKind, Transform, TransformKind, batch_clash,
};

fn rename(target: &str, new_name: &str) -> Rename {
    Rename {
        target: target.split("::").map(|p| p.as_bytes().to_vec()).collect(),
        kind: TargetKind::Class,
        new_name: new_name.as_bytes().to_vec(),
        dependent: Dependent::Offer,
        free_in: Vec::new(),
    }
}

fn request(batch: Vec<Rename>) -> Transform {
    Transform {
        kind: TransformKind::Rename,
        ownership: Ownership {
            owned: vec![b"/s".to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        },
        indivisible: true,
        rename: None,
        batch,
        script: None,
    }
}

fn version(bytes: &[u8]) -> u32 {
    (2..=5).find(|&v| Reader::open(bytes, Transform::KIND, v).is_ok()).unwrap()
}

#[test]
fn wp1005_a_request_of_two_renames_round_trips() {
    let mut second = rename("n::B", "D");
    second.free_in = vec![vec![b"dst".to_vec()]];
    for t in [
        request(vec![rename("n::A", "C"), rename("n::B", "D")]),
        request(vec![rename("n::A", "C"), second]),
    ] {
        t.validate().unwrap();
        let bytes = t.to_bytes();
        assert_eq!(version(&bytes), 5);
        assert_eq!(Transform::from_bytes(&bytes).unwrap(), t);
        assert_eq!(Transform::from_json(&t.to_json()).unwrap(), t);
        let text = dump(&bytes).unwrap();
        assert_eq!(undump(&parse(text.as_bytes()).unwrap()).unwrap(), bytes);
        // Each line is the request of that rename alone.
        let lines = t.lines();
        assert_eq!(lines.len(), 2);
        for (line, r) in lines.iter().zip(&t.batch) {
            assert_eq!((line.rename.as_ref(), line.batch.len()), (Some(r), 0));
            assert_eq!(line.ownership, t.ownership);
            line.validate().unwrap();
            assert!(version(&line.to_bytes()) < 5);
            assert_eq!(line.lines(), std::slice::from_ref(line));
        }
    }
}

#[test]
fn wp1005_a_request_no_command_writes_is_refused() {
    let refused = |t: &Transform, what: &str| {
        let e = t.validate().unwrap_err();
        assert!(e.contains(what), "{e}");
    };
    let two = || request(vec![rename("n::A", "C"), rename("n::B", "D")]);
    refused(&request(vec![rename("n::A", "C")]), "fewer than two renames");
    refused(&Transform { rename: Some(rename("n::E", "F")), ..two() }, "a batch beside");
    refused(&request(vec![rename("n::A", "C"), rename("n::A", "D")]), "a target is given twice");
    refused(&request(vec![rename("n::A", "C"), rename("m::B", "C")]), "a new name is given twice");
    let chain = "the new name is the last component of a target of the batch";
    refused(&request(vec![rename("n::A", "B"), rename("m::B", "C")]), chain);
    refused(&request(vec![rename("n::B", "C"), rename("n::A", "B")]), chain);
    refused(&request(vec![rename("n::A", "C"), rename("n::B", "B")]), "last component");
    refused(&request(vec![rename("n::A", "C"), rename("n::B", "while")]), "keyword");
    // Two targets of one last name are two targets.
    request(vec![rename("n::A", "C"), rename("m::A", "D")]).validate().unwrap();

    // The bytes of a version 5 request under version 4.
    let bytes = two().to_bytes();
    let r = Reader::open(&bytes, Transform::KIND, 5).unwrap();
    let mut w = Writer::new(Transform::KIND, 4);
    w.section(1, r.section(1).unwrap());
    assert!(Transform::from_bytes(&w.finish()).is_err());
}

#[test]
fn wp1005_the_clash_names_the_line_that_breaks_the_rule() {
    let clash = |list: &[(&str, &str)]| {
        let batch: Vec<Rename> = list.iter().map(|(from, to)| rename(from, to)).collect();
        batch_clash(&batch)
    };
    assert_eq!(clash(&[("A", "X"), ("B", "Y"), ("A", "Z")]), Some(BatchClash::Target(0, 2)));
    assert_eq!(clash(&[("A", "X"), ("n::B", "X")]), Some(BatchClash::NewName(0, 1)));
    assert_eq!(clash(&[("n::B", "X"), ("A", "B")]), Some(BatchClash::Chain(0, 1)));
    assert_eq!(clash(&[("A", "B"), ("n::B", "X")]), Some(BatchClash::Chain(1, 0)));
    assert_eq!(clash(&[("n::A", "X"), ("m::A", "Y")]), None);
}

#[test]
fn wp1005_the_lines_of_a_file() {
    let text = "# renames\n\nrename n::A B class # why\n  rename n::f g\nrename n::v w variable\n";
    let lines = rename_lines(text).unwrap();
    let found: Vec<_> = lines.iter().map(|r| (r.line, r.to.as_str())).collect();
    assert_eq!(found, [(3, "B"), (4, "g"), (5, "w")]);
    for (text, line, why) in [
        ("rename n::A B class\nmove n::C\n", 2, "`move`: not `rename "),
        ("\n\nrename n::A\n", 3, "`rename` needs"),
        ("rename n::A B struct\n", 1, "`struct`"),
    ] {
        let (at, what) = rename_lines(text).unwrap_err();
        assert_eq!(at, line, "{what}");
        assert!(what.contains(why), "{what}");
    }
}
