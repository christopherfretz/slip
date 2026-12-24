//! Which friends count: how the friend, its class and its other declaration
//! are written, and where the class is asked for.

use slip_model::container::{Reader, Writer};
use slip_model::digests::{GroupClass, SCHEME, tu_digest};
use slip_model::{Digest, Shard};

use super::super::{assert_verdict, declare, str_at};
use super::*;

const SEVEN: &str = "int main() { return 7; }\n";
const TAG: &str = "struct Tag { friend constexpr int flag(Tag); };\n";

/// A right image of a program that uses `text` and moves `legacy::E`.
fn renamed(name: &str, dep: &str, text: &str, standards: &'static [&'static str]) -> Program {
    program(name, dep, (&format!("{E}{text}{SEVEN}"), None), standards, SAME, SAME)
}

pub(super) fn refused() -> Vec<Program> {
    let asks = "int z = sizeof(Inj<int>);\n";
    let function = "template <class T> constexpr int flag(T);\n";
    let right = [
        ("in-the-source", INJ, asks),
        (
            "function-template-body",
            INJ,
            "template <class T> int g() { return sizeof(Inj<T>); }\nint z = g<int>();\n",
        ),
        ("lambda-body", INJ, "int z = [] { return int(sizeof(Inj<int>)); }();\n"),
        (
            "generic-lambda-body",
            INJ,
            "int z = [](auto x) { return int(sizeof(Inj<decltype(x)>)); }(1);\n",
        ),
        // Kiln has one kind for a class that was instantiated before its
        // explicit instantiation and one that was not.
        ("explicit-instantiation", INJ, "template struct Inj<int>;\n"),
        (
            "explicit-declaration",
            INJ,
            "extern template struct Inj<int>;\nint z = sizeof(Inj<int>);\n",
        ),
        // The class may be complete by the time the other declaration is read.
        (
            "declared-later",
            "struct Tag { };\ntemplate <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n",
            "int z = sizeof(Inj<int>);\nconstexpr int flag(Tag);\n",
        ),
    ];
    let mut all: Vec<Program> = right.iter().map(|(n, d, t)| renamed(n, d, t, ALL)).collect();
    let mut add = |name: &str, dep: &str, text: &str| all.push(renamed(name, dep, text, ALL));
    add(
        "friend-template",
        &format!(
            "{function}template <class T> struct Inj {{\n\
                  template <class U> friend constexpr int flag(U) {{ return 1; }}\n}};\n"
        ),
        asks,
    );
    add(
        "member-class",
        &format!(
            "{TAG}template <class T> struct Out {{\n\
                  struct In {{ friend constexpr int flag(Tag) {{ return 1; }} }};\n}};\n"
        ),
        "int z = sizeof(Out<int>::In);\n",
    );
    // Only the first declaration can delete it.
    add(
        "deleted",
        "struct Tag { };\ntemplate <class T> struct Inj { friend int flag(Tag) = delete; };\n",
        "int z = sizeof(Inj<int>);\nint flag(Tag);\n",
    );
    // Only another specialization declares the friend.
    add(
        "two-specializations",
        "struct Tag { };\n\
         template <class T, int I> struct Inj { friend constexpr int flag(Tag); };\n\
         template <class T> struct Inj<T, 1> { friend constexpr int flag(Tag) { return 1; } };\n",
        "int y = sizeof(Inj<int, 0>);\nint z = sizeof(Inj<int, 1>);\n",
    );
    // The friend moves too.
    let moving = "namespace legacy {\nstruct Tag { friend constexpr int flag(Tag); };\n\
        template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n}\n\
        int z = sizeof(legacy::Inj<int>);\n";
    add("moved", "", moving);
    // The image no longer asks for the class: `call-init` read backwards.
    all.push(program(
        "no-longer-asked",
        &format!(
            "{INJ}namespace legacy {{ inline int hit(const Inj<int>&) {{ return 1; }} }}\n\
             namespace acme {{ }}\nstruct A {{ template <class T> A(T) {{ }} }};\n\
             inline int hit(A) {{ return 0; }}\n"
        ),
        (&format!("{E}int x = hit(legacy::E{{}});\n{INIT}"), None),
        ALL,
        BACK,
        BACK,
    ));
    all
}

pub(super) fn accepted() -> Vec<Program> {
    let asks = "int z = sizeof(Inj<int>);\n";
    let hidden =
        "template <class T> struct Inj { friend constexpr int flag(const Inj&) { return 1; } };\n";
    let mut all = vec![
        // Found through the class alone, which must be complete for that.
        renamed("hidden", hidden, "int z = flag(Inj<int>{});\n", ALL),
        renamed("hidden-unused", hidden, asks, ALL),
        renamed("not-asked", INJ, "Inj<int>* p = nullptr;\n", ALL),
        renamed(
            "declared-only",
            &format!(
                "{TAG}template <class T> struct Inj {{ friend constexpr int flag(Tag); }};\n\
                      constexpr int flag(Tag) {{ return 1; }}\n"
            ),
            &format!("{asks}int y = flag(Tag{{}});\n"),
            ALL,
        ),
        renamed(
            "no-template",
            &format!("{TAG}struct Inj {{ friend constexpr int flag(Tag) {{ return 1; }} }};\n"),
            "int z = sizeof(Inj);\n",
            ALL,
        ),
        renamed(
            "explicit-specialization",
            &format!(
                "{TAG}template <class T> struct Inj {{ }};\n\
                      template <> struct Inj<int> {{ friend constexpr int flag(Tag) {{ return 1; }} }};\n"
            ),
            asks,
            ALL,
        ),
    ];
    // The hidden friend read where a variable's initializer asks for it.
    let dep = "template <int I> struct Inj { int v = I; friend constexpr int flag(const Inj&) { return 1; } };\n\
               template <int I> inline int vt = Inj<I>{}.v;\n";
    let named = "int w(int x = vt<1>);\n";
    let late = "extern int late; inline int look() { return late; }\nint early = look();\n\
                int late = flag(Inj<1>{});\n";
    let main = "int main() { return early == 1 ? 7 : 50; }\n";
    let (pre, post) = (
        format!("{E}{named}{late}{main}"),
        format!("{}{late}{named}{main}", E.replace("legacy", "acme")),
    );
    all.push(program("hidden-moved-over", dep, (&pre, Some(&post)), ALL, SAME, SAME));
    all
}

#[test]
fn a_friend_that_counts() {
    super::refused("friend-shapes", &refused());
}

#[test]
fn a_friend_that_does_not_count() {
    let (report, n) = verify("friend-none", &accepted());
    let found = found(&report);
    assert_eq!(u64_at(&report, "observers.verified"), n, "{found:#?}");
}

/// The outcome tier admits this observer of a closed world without the
/// friend, and not with it.
#[test]
fn no_tier_admits_the_friend() {
    let f = Fixture::new("friend-tier");
    let pre = "namespace legacy {\ninline int f(int) { return 1; }\n#ifdef WITNESS\n\
               inline int f(long) { return 2; }\n#endif\n\
               template <class T> int g(T t) { return f(t); }\n}\n";
    let post = "namespace acme {\n#ifdef WITNESS\ninline int f(int) { return 1; }\n\
                inline int f(long) { return 2; }\n#endif\n\
                template <class T> int g(T t) { return f(t); }\n#ifndef WITNESS\n\
                inline int f(int) { return 1; }\n#endif\n}\n";
    f.write("dep/d.h", &format!("inline int f(long) {{ return 3; }}\n{INJ}"));
    for (tree, header, space) in [("s", pre, "legacy"), ("post", post, "acme")] {
        f.write(&format!("{tree}/h.h"), &format!("#include \"d.h\"\n{header}"));
        let asks = "#ifdef ASKS\nint z = sizeof(Inj<int>);\n#endif\n";
        f.write(&format!("{tree}/a.cpp"), &format!("#include \"h.h\"\n{asks}"));
        let source = format!("#include \"h.h\"\nint use() {{ return {space}::g(1); }}\n");
        f.write(&format!("{tree}/b.cpp"), &source);
    }
    for std in ALL {
        for (asks, admitted) in [("", 1), (" -DASKS", 0)] {
            let entries = [
                entry(&f, "a.cpp", &format!("{std}{asks}")),
                entry(&f, "b.cpp", &format!("{std} -DWITNESS")),
            ];
            f.write("cdb.json", &format!("[{}]\n", entries.join(",\n")));
            let args = ["plan", "--db", "cdb.json", "--store", "store", "--closed-world"];
            let out = f.slip(&args);
            assert_eq!(out.code(), Some(0), "{out:?}");
            let plan = out.value("plan").unwrap().to_owned();
            let out = f.slip(&["parse", "--plan", &plan, "--store", "store", "-j", "2"]);
            assert_eq!(out.code(), Some(0), "{out:?}");
            f.write("rules.txt", "relocate legacy => :: acme\n");
            let mut roots = Vec::new();
            let img = image(&f, &mut roots);
            let mut args = img.clone();
            args.extend(["--owned", "s", "--readonly", "dep"]);
            let out = declare(&f, &plan, "rules.txt", &args);
            assert_eq!(out.code(), Some(0), "{out:?}");
            let mut args = img;
            args.extend(["--declared", "d.decl"]);
            let (out, report) = f.verify_report(&plan, &args);
            assert_verdict(&out, &report, "not_verified");
            let found = found(&report);
            assert_eq!(u64_at(&report, "observers.verified_by_outcome"), admitted, "{found:#?}");
            let friends: Vec<_> = found.iter().filter(|g| g.0 == KIND).collect();
            assert_eq!(friends.len() as u64, 1 - admitted, "{found:#?}");
        }
    }
}

/// The shard with the number of the digest scheme before this one, which is
/// the first byte of its section.
fn of_scheme_before(shard: &[u8]) -> Vec<u8> {
    const DIGESTS: u64 = 22;
    let read = Reader::open(shard, *b"SHRD", Shard::VERSION).unwrap();
    let mut out = Writer::new(*b"SHRD", read.version());
    for id in read.ids() {
        let mut payload = read.section(id).unwrap().to_vec();
        if id == DIGESTS {
            assert_eq!(u64::from(payload[0]), SCHEME);
            payload[0] -= 1;
        }
        out.section(id, &payload);
    }
    out.finish()
}

/// A store that an older slip wrote does not say whether an image has such a
/// friend (before scheme 5), or lacks marks of definitions that are emitted
/// unreferenced (before scheme 6, WP-609). It is refused, never read as an
/// image without them.
#[test]
fn an_older_store_is_not_an_image_without_the_friend() {
    let f = Fixture::new("friend-older-store");
    let p = &refused()[0];
    f.write("dep/d.h", &p.dep);
    f.write("s/m.cpp", &format!("#include \"d.h\"\n{}", p.pre));
    f.write("post/m.cpp", &format!("#include \"d.h\"\n{}", p.post));
    let entries: Vec<String> = ALL.iter().map(|std| entry(&f, "m.cpp", std)).collect();
    let (_, first) = report(&f, &entries, &[]);
    assert_refused(&first, 3);

    // The map shards as an older slip would have written them.
    let plan = str_at(&first, "plan").to_owned();
    let observers = f.observers(&plan);
    assert_eq!(observers.len(), 3);
    for (observer, _) in &observers {
        let path = f.shard_path(&plan, "map", 0, observer);
        let mut shard = Shard::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
        let digests = shard.digests.as_mut().unwrap();
        let own = digests.groups.iter_mut().find(|g| g.class == GroupClass::Tu).unwrap();
        // A map shard counts the friend and lists no units.
        assert_eq!((own.indeterminate, &own.units), (1, &None));
        (own.count, own.indeterminate) = (own.count - 1, 0);
        own.digest = Digest([7; 32]);
        digests.tu = tu_digest(&digests.groups);
        std::fs::write(&path, of_scheme_before(&shard.to_bytes())).unwrap();
    }
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    args.extend(["--declared", "d.decl"]);
    let (out, second) = f.verify_report(&plan, &args);
    assert_verdict(&out, &second, "not_verified");
    assert_eq!(u64_at(&second, "observers.failed"), 3, "{out:?}");
    for state in ["verified", "unchanged", "verified_by_outcome"] {
        assert_eq!(u64_at(&second, &format!("observers.{state}")), 0, "{state} {out:?}");
    }
    assert_eq!(out.stderr.matches("unknown digest scheme").count(), 3, "{out:?}");
}
