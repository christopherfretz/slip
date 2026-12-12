//! Head sites end to end (WP-387, `spec/landed/migrate/WP-387.md`; design
//! macro-viability §3.1, §3.4): `slip migrate run` respells a qualifier
//! written in a replacement list whose anchor is pasted or an argument, the
//! overlay carries the site's head obligation, and `slip verify --overlay`
//! holds every member. A family whose landings need two heads is pinned
//! (`family_split`) and lands on one side in the next round.
use super::*;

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
///
/// WP-405: held by Kiln WP-5163 (group 4): the relative head `X86::` is next
/// to the pasted terminal, and Kiln refuses its spelling (`LandingPasted`).
#[test]
fn wp387_p1_head_site_overlay_verified() {
    let files = [("m.cpp", P1), ("x86.def", X86_DEF)];
    if held_by_kiln("wp387_p1", &migrate_summary("wp387_p1", &files, ""), WP5163) {
        return;
    }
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

/// p6a: `get_A` pinned, `get_B` would move. The head's landings need two
/// heads (`family_split`); the refusal pins `get_B`, and the next round
/// lands the family together in `legacy` (the `TOGETHER` line): the
/// qualifier is kept, the run is refusal-free and verified.
#[test]
fn wp387_p6a_family_split_pins_and_lands_together() {
    let (summary, posts, overlay, report) =
        run_and_verify("wp387_p6a", &[("m.cpp", P6A)], "stay legacy::X86::get_A\n");
    assert!(posts[0].contains("#define GET(N) legacy::X86::get_##N()"), "{}", posts[0]);
    assert!(posts[0].contains("acme::other()"), "{}", posts[0]);
    assert!(overlay.heads.is_empty());
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).map_or(0, <[_]>::len);
    assert!(rounds >= 2, "{summary:?}");
    assert_verified("wp387_p6a", &overlay, &report, &posts);
}

/// C2 with a template anchor (the shape of `wp334`'s macro before it was
/// made pasted): `BOX(Box)` writes the head `legacy::cl` in the list and
/// the anchor as an argument. The head is respelled `::acme::cl`; the
/// overlay's head lists `Box`, which holds.
///
/// WP-405: held by Kiln (`InsideMacroInvocation`, not yet a request): Kiln
/// refuses the head `legacy::cl`, so round 1 pins `Box`, which stays.
#[test]
fn wp387_c2_template_anchor_head_verified() {
    let src = "namespace legacy { namespace cl { template<class T> struct Box { T value; }; inline int sibling() { return 3; } } }\n\
        #define BOX(T) legacy::cl::T\n\
        int main() { return BOX(Box)<int>{legacy::cl::sibling()}.value - 3; }\n";
    let summary = migrate_summary("wp387_c2_box", &[("m.cpp", src)], "");
    if pinned_by_kiln("wp387_c2_box", &summary, INSIDE_MACRO) {
        return;
    }
    let (_, posts, overlay, report) = run_and_verify("wp387_c2_box", &[("m.cpp", src)], "");
    assert!(posts[0].contains("#define BOX(T) ::acme::cl::T\n"), "{}", posts[0]);
    assert_eq!(overlay.heads.len(), 1, "{:?}", overlay.heads);
    let idents: Vec<&[u8]> = overlay.heads[0].members.iter().map(|m| &m.ident[..]).collect();
    assert_eq!(idents, [&b"Box"[..]]);
    assert_verified("wp387_c2_box", &overlay, &report, &posts);
}

/// H1 (a) on WP-378's registry shape: `RC::node` and `Registry<RC::type>`
/// are no longer class X by their tails; the run pins `legacy::Registry`
/// alone, completes, and its image verifies.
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
///
/// WP-405: held by Kiln WP-5163 (group 4): the relative head `X86::` is next
/// to the pasted terminal, and Kiln refuses its spelling (`LandingPasted`).
#[test]
fn wp387_raised_keep_landing_has_a_member() {
    let src = "namespace legacy {\nnamespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } }\n#define GET(N) X86::get_##N()\ninline int m() { return GET(A); }\ninline int s() { return GET(B); }\n}\nint main() { return legacy::m() + legacy::s() - 3; }\n";
    let policy = "stay legacy::X86::get_A\nstay legacy::X86::get_B\nstay legacy::s\n";
    let summary = migrate_summary("wp387_raised_keep", &[("m.cpp", src)], policy);
    if held_by_kiln("wp387_raised_keep", &summary, WP5163) {
        return;
    }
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
/// heads differ by the landings' holders, so no anchor moves. The
/// `family_split` pins the moving holder `legacy::a::user()`; the next round
/// keeps the head as written, the mover beside it (`other`) moves, and the
/// run is refusal-free and verified.
#[test]
fn wp387_family_split_without_a_moving_anchor_lands() {
    let src = "namespace legacy {\nnamespace a { namespace X86 { inline int get_A() { return 1; } } }\nnamespace b { namespace X86 { inline int get_A() { return 2; } } }\n#define GET(N) X86::get_##N()\nnamespace a { inline int user() { return GET(A); } }\nnamespace b { inline int user() { return GET(A); } }\ninline int other() { return 0; }\n}\nint main() { return legacy::a::user() + legacy::b::user() + legacy::other() - 3; }\n";
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n";
    let (summary, posts, overlay, report) =
        run_and_verify("wp387_split_no_mover", &[("m.cpp", src)], policy);
    assert!(posts[0].contains("#define GET(N) X86::get_##N()\n"), "{}", posts[0]);
    assert!(posts[0].contains("acme::other()"), "{}", posts[0]);
    assert!(overlay.heads.is_empty(), "{:?}", overlay.heads);
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).map_or(0, <[_]>::len);
    assert!(rounds >= 2, "{summary:?}");
    assert_verified("wp387_split_no_mover", &overlay, &report, &posts);
}

/// The `S6` pins a round's stay set took (`stay-explain.<round>`), by name.
fn s6_pins(store: &Path, round: usize) -> Vec<String> {
    let stays = fs::read_to_string(store.join(format!("stay-explain.{round}"))).unwrap();
    stays
        .lines()
        .filter_map(|row| row.strip_prefix("S6\tpin\t"))
        .map(|row| row.split('\t').next().unwrap().to_owned())
        .collect()
}

/// Review round 2, F5: a refusal that pins a pair's subjects (the relative
/// target `sys` of `using namespace sys;`, written from the root behind the
/// inline `legacy::v1`: `inline_view`, which pins the pair's subject
/// `legacy::sys::moving_sys()`) beside F1's holder-only `family_split` in the
/// same unit. The split is an independent cure (its holder `legacy::a::user()`
/// is a mover), so the pair's pins wait a round: the first round pins the
/// holder only, and the second the pair's subject. Without the holders in
/// the curing check, the first round would pin both.
///
/// WP-405: held by Kiln WP-5162 (group 3): `with_split_segments` refuses the
/// unit whole (`NoEvidence`). (The pair's refusal was `inline_view`, a branch
/// WP-405 deleted.)
#[test]
fn wp387_family_split_holder_defers_a_pair_refusal() {
    const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\ninline namespace v1 {\n\
        namespace sys {\nint stays_sys();\n}\n}\n}\n";
    const OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        inline namespace v1 {\nnamespace sys { int moving_sys(); }\n}\n}\n";
    const A: &str = "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
        namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n\
        namespace legacy {\n\
        namespace a { namespace X86 { inline int get_A() { return 1; } } }\n\
        namespace b { namespace X86 { inline int get_A() { return 2; } } }\n\
        #define GET(N) X86::get_##N()\n\
        namespace a { inline int user() { return GET(A); } }\n\
        namespace b { inline int user() { return GET(A); } }\n}\n\
        int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys() + legacy::a::user() + legacy::b::user(); }\n";
    let root = test_root("wp387_split_defers_pair");
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (rel, text) in [("dep/keep.h", DEP), ("own.h", OWN), ("a.cpp", A)] {
        fs::write(src.join(rel), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let policy = root.join("policy");
    fs::write(
        &policy,
        "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n",
    )
    .unwrap();
    let store = root.join("store");
    let summary = root.join("summary.json");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--policy", &policy),
        ("--db", &cdb),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--store", &store),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &summary),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    if held_by_kiln("wp387_split_defers_pair", &summary, WP5162) {
        return;
    }
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    assert!(rounds.len() >= 3, "{summary:?}");
    let sites = |round: usize, reason: &str| {
        get_field(&rounds[round], "sites_by_reason").and_then(|s| get_u64(s, reason))
    };
    // Round 1: the split refuses and pins its holder; the pair's refusal waits.
    assert_eq!(sites(0, "macro_body"), Some(1), "{summary:?}");
    assert_eq!(sites(0, "inline_view"), None, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1), "{summary:?}");
    assert_eq!(s6_pins(&store, 2), ["legacy::a::user()"]);
    // Round 2: the holder stays, and the pair's refusal pins its subject.
    assert_eq!(sites(1, "macro_body"), None, "{summary:?}");
    assert_eq!(sites(1, "inline_view"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(1), "{summary:?}");
    assert_eq!(s6_pins(&store, 3), ["legacy::a::user()", "legacy::sys::moving_sys()"]);
}
