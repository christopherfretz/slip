//! Head sites end to end (WP-387, `spec/landed/migrate/WP-387.md`; design
//! macro-viability §3.1, §3.4): `slip migrate run` respells a qualifier
//! written in a replacement list whose anchor is pasted or an argument, the
//! overlay carries the site's head obligation, and `slip verify --overlay`
//! holds every member. No image is written for a family whose landings need two
//! heads (`family_split`).
use super::*;
use wp276_reader_veto::refused_under;

/// `slip migrate run` (`legacy` to `acme`) over `files` (the first the one
/// translation unit), then `slip verify --overlay` over its overlay:
/// the summary, the post image of every file, the overlay and the report.
fn run_and_verify(
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
) -> (Value, Vec<String>, Overlay, Value) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (rel, text) in files {
        fs::write(src.join(rel), text).unwrap();
    }
    let main = files[0].0;
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &[main]);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--policy", &policy_path),
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    args.extend(one_pass(&[]));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");

    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", &cdb), ("--owned", &src), ("--store", &verify_store)] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();

    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let (overlay, posts) = {
        let from = Store::open(&root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&verify_store, Access::Exclusive).unwrap();
        let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        for f in &overlay.files {
            to.publish_blob(&from.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
        }
        assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
        let posts = files
            .iter()
            .map(|(rel, text)| {
                let path = src.join(rel);
                match overlay.find(path.as_os_str().as_bytes()) {
                    Some(i) => String::from_utf8(
                        from.read_blob(&overlay.files[i].post.content).unwrap().unwrap(),
                    )
                    .unwrap(),
                    None => (*text).to_owned(),
                }
            })
            .collect();
        (overlay, posts)
    };

    let report = root.join("verify.json");
    let mut args = os(&["verify", "--plan", &plan, "--overlay", &id.to_string(), "-j", "1"]);
    for (flag, path) in [
        ("--store", &verify_store),
        ("--declared", &root.join("declared.decl")),
        ("--report", &report),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert!(matches!(code, 0 | 1), "{tag}: {out}\n{err}");
    (summary, posts, overlay, json::parse(&fs::read(report).unwrap()).unwrap())
}

/// The run is `verified`, and every spelled obligation and head member
/// passed.
fn assert_verified(tag: &str, overlay: &Overlay, report: &Value, posts: &[String]) {
    assert_eq!(get_str(report, "verdict"), Some("verified"), "{tag}: {report:?}\n{posts:#?}");
    let members: usize = overlay.heads.iter().map(|h| h.members.len()).sum();
    let spellings = get_field(report, "spellings").unwrap();
    let all = (overlay.spellings.len() + members) as u64;
    assert_eq!(get_u64(spellings, "obligations"), Some(all), "{tag}: {spellings:?}");
    assert_eq!(get_u64(spellings, "passed"), Some(all), "{tag}: {spellings:?}");
}

const X86_DEF: &str = "\
#ifndef X86_FEATURE_COMPAT
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) X86_FEATURE(ENUM, STR)
#endif
#ifndef X86_FEATURE
#define X86_FEATURE(ENUM, STR)
#endif
X86_FEATURE_COMPAT(CMOV, \"cmov\", 0)
X86_FEATURE_COMPAT(AVX, \"avx\", 12)
X86_FEATURE(NF, \"nf\")
#undef X86_FEATURE_COMPAT
#undef X86_FEATURE
";

/// Proof p1 in `legacy`: `:740`'s qualifier `legacy::X86::` before a
/// pasted anchor, read under the forwarding default.
const P1: &str = "\
namespace legacy { namespace X86 {
enum ProcessorFeatures {
#define X86_FEATURE(ENUM, STR) FEATURE_##ENUM,
#include \"x86.def\"
  CPU_FEATURE_MAX
};
int parse(const char *s);
} }
int legacy::X86::parse(const char *s) {
  int r = 0;
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + legacy::X86::FEATURE_##ENUM;
#include \"x86.def\"
  return r;
}
int main() { return legacy::X86::parse(\"avx\") == 2 ? 0 : 1; }
";

/// p1, all moved (`-DMOVED -DQSITE`): the qualifier is respelled
/// `::acme::X86`, the anchor's paste untouched; the overlay's one head
/// obligation lists the two enumerators the site's two expansions make,
/// and both hold.
#[test]
fn wp387_p1_head_site_overlay_verified() {
    let files = [("m.cpp", P1), ("x86.def", X86_DEF)];
    let (_, posts, overlay, report) = run_and_verify("wp387_p1", &files, "");
    let want = "#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + ::acme::X86::FEATURE_##ENUM;";
    assert!(posts[0].lines().any(|l| l == want), "{}", posts[0]);
    assert_eq!(posts[1], X86_DEF, "the list is never edited");
    assert_eq!(overlay.heads.len(), 1, "{:?}", overlay.heads);
    let idents: Vec<&[u8]> = overlay.heads[0].members.iter().map(|m| &m.ident[..]).collect();
    assert_eq!(idents, [&b"FEATURE_AVX"[..], b"FEATURE_CMOV"]);
    assert_verified("wp387_p1", &overlay, &report, &posts);
}

/// Proof p6a in `legacy`, the family together, and a mover beside it.
const P6A: &str = "\
namespace legacy { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }
namespace legacy { inline int other() { return 0; } }
#define GET(N) legacy::X86::get_##N()
int main() { return GET(A) + GET(B) + legacy::other() == 3 ? 0 : 1; }
";

/// p6a: `get_A` stays by policy and `get_B` moves, but one written head serves both
/// pasted names (`family_split`): wherever it points, one of the calls finds nothing.
/// The list has the head beside the call (WP-1055).
#[test]
fn wp387_p6a_family_split_is_refused() {
    let causes =
        refused_under("wp387_p6a", &[("m.cpp", P6A)], &["m.cpp"], "stay legacy::X86::get_A\n");
    assert_eq!(causes, ["place_read_two_ways m.cpp:3", "sema_no_member m.cpp:4"]);
}

/// C2 with a template anchor (the shape of `wp334`'s macro before it was
/// made pasted): `BOX(Box)` writes the head `legacy::cl` in the list and
/// the anchor as an argument. The head is respelled `::acme::cl`; the
/// overlay's head lists `Box`, which holds.
#[test]
fn wp387_c2_template_anchor_head_verified() {
    let src = "namespace legacy { namespace cl { template<class T> struct Box { T value; }; inline int sibling() { return 3; } } }\n\
        #define BOX(T) legacy::cl::T\n\
        int main() { return BOX(Box)<int>{legacy::cl::sibling()}.value - 3; }\n";
    let (_, posts, overlay, report) = run_and_verify("wp387_c2_box", &[("m.cpp", src)], "");
    assert!(posts[0].contains("#define BOX(T) ::acme::cl::T\n"), "{}", posts[0]);
    assert_eq!(overlay.heads.len(), 1, "{:?}", overlay.heads);
    let idents: Vec<&[u8]> = overlay.heads[0].members.iter().map(|m| &m.ident[..]).collect();
    assert_eq!(idents, [&b"Box"[..]]);
    assert_verified("wp387_c2_box", &overlay, &report, &posts);
}

/// H1 (a) on WP-378's registry shape: `RC::node` and `Registry<RC::type>`
/// are no longer class X by their tails; everything moves, and the image verifies.
#[test]
fn wp387_h1a_registry_lands_verified() {
    use super::wp378_namespace_pin::{WP378_REGISTRY, WP378_REGISTRY_USER};
    let files = [("a.cpp", WP378_REGISTRY_USER), ("own.h", WP378_REGISTRY)];
    let (_, posts, overlay, report) = run_and_verify("wp387_h1a_registry", &files, "");
    assert_verified("wp387_h1a_registry", &overlay, &report, &posts);
}

/// Review round 1, F2 (`spec/landed/migrate/WP-387.md` §6): a relative head
/// `X86::` read by two landings. `m()` moves (its P0 an edit,
/// `::legacy::X86`), `s()` stays (its P0 a keep, raised to the same rooted
/// head by rule 3). The anchors differ (`get_A`, `get_B`) and both stay. The
/// one written head carries the member of both landings, the raised keep's
/// included; without `get_B` verify fails the obligation (WP-385 §4 rule 5:
/// a spelling that is no member's fails every member).
#[test]
fn wp387_raised_keep_landing_has_a_member() {
    let src = "namespace legacy {\nnamespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } }\n#define GET(N) X86::get_##N()\ninline int m() { return GET(A); }\ninline int s() { return GET(B); }\n}\nint main() { return legacy::m() + legacy::s() - 3; }\n";
    let policy = "stay legacy::X86::get_A\nstay legacy::X86::get_B\nstay legacy::s\n";
    let (_, posts, overlay, report) =
        run_and_verify("wp387_raised_keep", &[("m.cpp", src)], policy);
    assert!(posts[0].contains("#define GET(N) ::legacy::X86::get_##N()\n"), "{}", posts[0]);
    assert_eq!(overlay.heads.len(), 1, "{:?}", overlay.heads);
    let idents: Vec<&[u8]> = overlay.heads[0].members.iter().map(|m| &m.ident[..]).collect();
    assert_eq!(idents, [&b"get_A"[..], b"get_B"]);
    assert_verified("wp387_raised_keep", &overlay, &report, &posts);
}

/// Review round 1, F1 (`spec/landed/migrate/WP-387.md` §3, H3): a relative
/// head expanded in two scopes whose `X86` are different namespaces. Both
/// anchors stay (policy), `a::user` moves and `b::user` stays: the rooted
/// heads differ by the landings' holders, so no one text of the head is right in
/// both. Kept, it names nothing in the moved `acme::a`.
#[test]
fn wp387_family_split_by_the_holders_is_refused() {
    let src = "namespace legacy {\nnamespace a { namespace X86 { inline int get_A() { return 1; } } }\nnamespace b { namespace X86 { inline int get_A() { return 2; } } }\n#define GET(N) X86::get_##N()\nnamespace a { inline int user() { return GET(A); } }\nnamespace b { inline int user() { return GET(A); } }\ninline int other() { return 0; }\n}\nint main() { return legacy::a::user() + legacy::b::user() + legacy::other() - 3; }\n";
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n";
    let causes = refused_under("wp387_split_no_mover", &[("m.cpp", src)], &["m.cpp"], policy);
    assert_eq!(causes, ["place_read_two_ways m.cpp:4", "sema_undeclared_var_use m.cpp:4"]);
}

/// The dependency's part of the namespace that `split` divides, and the owned one.
const SPLIT_PAIR: [(&str, &str); 2] = [
    (
        "dep/keep.h",
        "#pragma once\nnamespace legacy {\nint dep_anchor();\ninline namespace v1 {\n\
         namespace sys {\nint stays_sys();\n}\n}\n}\n",
    ),
    (
        "own.h",
        "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
         inline namespace v1 {\nnamespace sys { int moving_sys(); }\n}\n}\n",
    ),
];
const SPLIT_BODIES: &str = "namespace legacy { int owned_fn() { return 1; } \
    namespace sys { int moving_sys() { return 2; } } }\n";
/// F1's `family_split`: one macro names a head that two stayers share.
const SPLIT_HEAD: &str = "namespace legacy {\n\
    namespace a { namespace X86 { inline int get_A() { return 1; } } }\n\
    namespace b { namespace X86 { inline int get_A() { return 2; } } }\n\
    #define GET(N) X86::get_##N()\n\
    namespace a { inline int user() { return GET(A); } }\n\
    namespace b { inline int user() { return GET(A); } }\n}\n";
const SPLIT_POLICY: &str =
    "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n";

/// WP-1045: `using namespace sys;` finds a namespace behind the inline `legacy::v1`. Beside
/// the pair that the directive before it gets, `sys` is ambiguous, and the new name alone
/// loses `stays_sys`. Both names in full are the right text.
#[test]
fn a_relative_directive_behind_a_pair_gets_both_names_in_full() {
    let a = format!(
        "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n{SPLIT_BODIES}\
         int user() {{ return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }}\n"
    );
    let files = [SPLIT_PAIR[0], SPLIT_PAIR[1], ("a.cpp", &a)];
    let written = [
        "+using namespace legacy; using namespace ::acme;\n",
        "+using namespace ::legacy::v1::sys; using namespace ::acme::v1::sys;\n",
    ];
    wp343_published("wp1045-both-in-full", &files, &["a.cpp"], &written);
}

/// The same directive beside F1's `family_split` in one unit. It has a right text, so the run
/// names the head alone.
#[test]
fn wp387_family_split_beside_a_directive_that_gets_its_text_is_named_alone() {
    let a = format!(
        "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n{SPLIT_BODIES}{SPLIT_HEAD}\
         int user() {{ return owned_fn() + dep_anchor() + stays_sys() + moving_sys() \
         + legacy::a::user() + legacy::b::user(); }}\n"
    );
    let files = [SPLIT_PAIR[0], SPLIT_PAIR[1], ("a.cpp", &a)];
    let causes = refused_under("wp387_split_beside_pair", &files, &["a.cpp"], SPLIT_POLICY);
    assert_eq!(causes, ["place_read_two_ways a.cpp:8", "sema_undeclared_var_use a.cpp:8"]);
}
