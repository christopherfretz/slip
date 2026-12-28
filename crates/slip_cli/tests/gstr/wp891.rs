//! The gaps of accepted printed arguments in a verify shard (`spec/model.md` §8.11).
use super::*;
use slip_model::relaxed::Gap;

/// Two readers whose literals change, verified through the worker: each stored pair has
/// the gap of its own literal in the source and in the image. The second argument
/// begins with a macro of the command line, whose tokens touch in no file, the third
/// with one of a file that is no UTF-8: its offsets are not those of the disk.
#[test]
fn wp891_the_stored_gap_is_in_the_source_and_in_the_image() {
    let src = "\
#include \"r.h\"
namespace legacy { int one(); }
void say(const char *, int);
#define SAID(x) say(#x, x)
#define F(y) say(#y, y)
#define E(x) F(x)
void plain() { SAID(legacy::one()); }
void hops() { E(SUM + legacy::one()); }
void recoded() { E(TWO + legacy::one()); }
void apart() { SAID(legacy :: one ( )); }
";
    let fx = Fx::new("wp891", &[("a.cpp", src), ("r.h", "")]);
    std::fs::write(fx.subject.join("r.h"), b"// \xff\n#define TWO 1+2\n").unwrap();
    let o = fx.observer("a.cpp", &["-DSUM=1+2"], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::one()");
    let edits = vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::one", 0, spelled(0, "acme::one")),
        ("legacy::one", 1, spelled(0, "acme::one")),
        ("legacy::one", 2, spelled(0, "acme::one")),
        ("legacy :: one", 0, spelled(0, "acme :: one")),
    ];
    let (ov, ov_id) = fx.build_overlay(&[("a.cpp", edits)], vec![key]);
    let declared = ns_declared("acme", "legacy", vec![]);
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, declared);
    assert_verified_with_strings("wp891", &shard);

    let image = src.replace("legacy", "acme");
    let gap = |text: &str, reader: &str, name: &str| {
        let use_ = text.find(reader).expect("the reader");
        let offset = use_ + text[use_..].find(name).expect("the name") + name.len();
        Gap { path: fx.path("a.cpp"), offset: offset as u64 }
    };
    let pair = |reader: &str| (gap(src, reader, "legacy"), gap(&image, reader, "acme"));
    let read = Shard::from_bytes(&shard.to_bytes()).expect("the stored form");
    assert_eq!(read, shard);
    let of = |name: &str| {
        let mut accepted = read.relaxed.iter().flatten().filter(|a| a.name.contains(name));
        let entry = accepted.next().expect("an accepted pair");
        assert_eq!((entry.strings, accepted.count()), (1, 0), "{name}");
        entry.gaps.clone()
    };
    assert_eq!(of("plain"), [pair("plain")]);
    assert_eq!(of("hops"), [pair("hops")]);
    assert_eq!(of("recoded"), [pair("recoded")]);
    assert_eq!(of("apart"), []);
}
