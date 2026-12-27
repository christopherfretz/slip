//! WP-783: `slip declare` and the using-declarations of a read-only macro
//! (`spec/verify.md` §2.1, `spec/digest.md` §11).
use super::*;
use slip_model::container::{Reader, Writer};

const DEP: &str = "namespace lib { struct X {}; inline int q(X, int) { return 1; } }\n\
                   #define USE() using ::lib::q;\n";
const PRE: &str = "#include \"dep/d.h\"\n\
                   namespace acme { USE() inline int old() { return 0; } }\n\
                   namespace legacy { int go() { return 1; } }\n";
const POST: &str = "#include \"dep/d.h\"\n\
                    namespace acme { USE() inline int old() { return 0; } }\n\
                    namespace acme { int go() { return 1; } }\n";
/// The scheme before WP-783.
const BEFORE: u64 = 8;

/// `shard` with the number `scheme` in its digests, the first byte of their
/// section. The format itself writes no number but its own.
fn numbered(shard: &[u8], scheme: u64) -> Vec<u8> {
    const DIGESTS: u64 = 22;
    let read = Reader::open(shard, *b"SHRD", Shard::VERSION).unwrap();
    let mut out = Writer::new(*b"SHRD", read.version());
    for id in read.ids() {
        let mut payload = read.section(id).unwrap().to_vec();
        if id == DIGESTS {
            assert_eq!(u64::from(payload[0]), SCHEME);
            payload[0] = u8::try_from(scheme).unwrap();
        }
        out.section(id, &payload);
    }
    out.finish()
}

/// What the store of a run holds before `declare` reads it.
#[derive(Clone, Copy)]
struct Written {
    /// The list lacks the using-declaration of the macro, as before WP-783.
    without: bool,
    /// The scheme of the list, and that of the shard's digests.
    list: u64,
    digests: u64,
}

/// `declare` with `enumerate` and, where it ends well, `verify` of the right
/// image, over the store that `written` describes.
fn run(std: &str, name: &str, written: Written) -> (Output, Option<Output>) {
    let fx = Fixture::new(&format!("wp783-{name}-{}", &std[3..]));
    for (root, text) in [("pre", PRE), ("post", POST)] {
        fx.write(&format!("{root}/dep/d.h"), DEP);
        fx.write(&format!("{root}/m.cpp"), text);
    }
    let db = fx.db("cdb.json", &[("pre/m.cpp", &format!("clang++ -std={std} -c pre/m.cpp"))]);
    let (store, pre, post) = (fx.path("store"), fx.path("pre"), fx.path("post"));
    let dep = fx.path("pre/dep");
    let owned = ["--store", s(&store), "--owned", s(&pre), "--readonly", s(&dep)];
    let parsed = fx.slip(&[&["parse", "--db", s(&db)][..], &owned].concat());
    assert_code(&parsed, 0, "parse");
    let plan = parse_hex_line(&parsed.stdout, "plan ");

    {
        let st = Store::open(&store, Access::Shared).unwrap();
        let observer = read_plan(&st, &plan).observers[0].id;
        let bytes = st.read_shard(&plan, Phase::Map, 0, &observer).unwrap().unwrap();
        let mut shard = Shard::from_bytes(&bytes).unwrap();
        let lists = &mut shard.owned_lists.as_mut().unwrap().lists;
        assert_eq!(lists.len(), 1);
        let mut list = OwnedList::from_bytes(&st.read_blob(&lists[0]).unwrap().unwrap()).unwrap();
        list.scheme = written.list;
        if written.without {
            let mut left_out = 0;
            for space in &mut list.spaces {
                for entries in [&mut space.wide, &mut space.local] {
                    let all = entries.len();
                    entries.retain(|e| !e.name.contains("<using "));
                    left_out += all - entries.len();
                }
            }
            assert_eq!(left_out, 1, "{:?}", list.spaces);
        }
        lists[0] = st.publish_blob(&list.to_bytes()).unwrap();
        let bytes = numbered(&shard.to_bytes(), written.digests);
        // Past the store, which publishes no shard that it cannot read.
        std::fs::write(st.shard_path(&plan, Phase::Map, 0, &observer), bytes).unwrap();
    }

    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let (decl, review, plan) = (fx.path("out.decl"), fx.path("review.txt"), plan.to_string());
    let image = ["--root", s(&pre), "--post", s(&post)];
    let mut args = vec!["declare", "--plan", &plan, "--from", s(&text), "--out", s(&decl)];
    args.extend(["--existing-list", s(&review)]);
    let declared = fx.slip(&[&args[..], &owned, &image].concat());
    if declared.status.code() != Some(0) {
        assert!(!decl.exists() && !review.exists() && !store.join("existing").exists());
        return (declared, None);
    }
    let args = ["verify", "--plan", &plan, "--store", s(&store), "--declared", s(&decl)];
    let verified = fx.slip(&[&args[..], &image].concat());
    (declared, Some(verified))
}

fn last_line(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).lines().last().unwrap_or_default().to_owned()
}

/// A store that an older binary wrote lists no using-declaration of a read-only
/// macro. It is refused, never read as the list of this binary.
#[test]
fn wp783_an_older_store_is_refused() {
    for std in ["c++17", "c++23"] {
        // This binary's own store: the right image is verified.
        let own = Written { without: false, list: SCHEME, digests: SCHEME };
        let (declared, verified) = run(std, "own", own);
        assert_code(&declared, 0, std);
        assert_eq!(last_line(&verified.unwrap()), "verdict verified", "{std}");

        // The whole store of an older binary, and its list alone: `declare`
        // refuses, says why, and writes nothing.
        let shard = Written { without: true, list: BEFORE, digests: BEFORE };
        let list = Written { digests: SCHEME, ..shard };
        for (name, written, says) in [
            ("shard", shard, "unknown digest scheme".to_owned()),
            ("list", list, format!("key scheme is {BEFORE}, expected {SCHEME}")),
        ] {
            let (declared, _) = run(std, name, written);
            assert_code(&declared, 3, name);
            let err = String::from_utf8_lossy(&declared.stderr);
            assert!(err.contains(&says), "{std} {name}: {err}");
        }

        // Why the number is needed: the older list under this number is read,
        // and the right image is not verified.
        let unseen = Written { list: SCHEME, digests: SCHEME, ..shard };
        let (declared, verified) = run(std, "unseen", unseen);
        assert_code(&declared, 0, std);
        assert_eq!(last_line(&verified.unwrap()), "verdict not verified", "{std}");
    }
}

/// Only a using-declaration at namespace scope belongs where it is written. One
/// of a class keeps the rule for a name token: a line that names it is answered
/// as before. (One in a function body has no unit that a line could name.)
#[test]
fn wp783_a_line_that_names_a_using_declaration_of_a_class_is_refused() {
    const DEP: &str = "namespace lib { struct L { int f(int) { return 2; } }; int q(int); }\n\
                       #define USE_F() using ::lib::L::f;\n\
                       #define USE_Q() using ::lib::q;\n";
    const PRE: &str = "#include \"dep/d.h\"\n\
                       namespace legacy { USE_Q() struct C : lib::L { USE_F() }; }\n\
                       int go() { return legacy::C().f(1); }\n";
    let fx = Fixture::new("wp783-class-line");
    for (root, text) in [("pre", PRE.to_owned()), ("post", PRE.replace("legacy", "acme"))] {
        fx.write(&format!("{root}/dep/d.h"), DEP);
        fx.write(&format!("{root}/m.cpp"), &text);
    }
    let db = fx.db("cdb.json", &[("pre/m.cpp", "clang++ -std=c++17 -c pre/m.cpp")]);
    let (store, pre, post) = (fx.path("store"), fx.path("pre"), fx.path("post"));
    let dep = fx.path("pre/dep");
    let owned = ["--store", s(&store), "--owned", s(&pre), "--readonly", s(&dep)];
    let parsed = fx.slip(&[&["parse", "--db", s(&db)][..], &owned].concat());
    assert_code(&parsed, 0, "parse");
    let plan = parse_hex_line(&parsed.stdout, "plan ").to_string();

    let decl = fx.path("out.decl");
    for (line, refused) in [
        ("relocate legacy::C::<using ::lib::L::f> => acme::D :: =", true),
        ("relocate legacy => :: acme\nexisting legacy::C::<using ::lib::L::f>", true),
        ("relocate legacy => :: acme\nexisting legacy::<using ::lib::q>", false),
    ] {
        let text = fx.write("decl.txt", &format!("{line}\n"));
        let mut args = vec!["declare", "--plan", &plan, "--from", s(&text), "--out", s(&decl)];
        args.extend(["--root", s(&pre), "--post", s(&post)]);
        let out = fx.slip(&[&args[..], &owned].concat());
        let err = String::from_utf8_lossy(&out.stderr);
        assert_code(&out, i32::from(refused), line);
        assert_eq!(
            err.contains("`legacy::C::<using ::lib::L::f>` is a dependency entity"),
            refused,
            "{line}: {err}"
        );
    }
}
