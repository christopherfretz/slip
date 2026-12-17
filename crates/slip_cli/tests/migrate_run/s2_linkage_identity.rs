//! S2 linkage-identity guard tests: when an external-linkage mangled entity
//! stays because its definition is absent from the closed world
//! (`S2:declared_only`), moving a type or template argument that enters its
//! linkage identity must refuse with `linkage_identity` and pin the moving
//! culprits so the post-image still links against the unseen provider.
use super::*;

struct RunOutcome {
    root: case_scratch::Scratch,
    summary: Value,
    pins: Vec<String>,
    patch: String,
}

fn run_s2_case(tag: &str, files: &[(&str, &str)], cdb_units: &[&str]) -> RunOutcome {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (rel, body) in files {
        let path = src.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, body).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), cdb_units);
    let policy = root.join("policy");
    fs::write(&policy, "").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
        ("--patch", &root.join("final.patch")),
        ("--relative-to", &src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else {
        panic!("{tag}: rounds: {summary:?}");
    };
    let pins = (1..=rounds.len())
        .map(|n| fs::read_to_string(root.join(format!("store/pins-explain.{n}"))).unwrap())
        .collect();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    RunOutcome { root, summary, pins, patch }
}

/// Compile `unseen_provider` against the pre-image headers, compile `client_tus`
/// against the post-image VFS overlay, link them into one binary, and run it.
fn link_and_run_with_provider(
    tag: &str,
    root: &Path,
    client_tus: &[&str],
    unseen_provider: Option<(&str, &str)>,
) {
    let src = root.join("src");
    let vfs = root.join("vfs.json");
    let mut objs = Vec::new();
    if let Some((name, body)) = unseen_provider {
        let p_src = root.join(name);
        let p_obj = root.join("provider.o");
        fs::write(&p_src, body).unwrap();
        let out = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-c"])
            .arg(format!("-I{}", src.display()))
            .arg(&p_src)
            .arg("-o")
            .arg(&p_obj)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{tag}: compile unseen provider: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        objs.push(p_obj);
    }
    for (idx, tu) in client_tus.iter().enumerate() {
        let obj = root.join(format!("client_{idx}.o"));
        let out = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-c"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(&vfs)
            .arg(src.join(tu))
            .arg("-o")
            .arg(&obj)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{tag}: compile post {tu}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        objs.push(obj);
    }
    let bin = root.join("prog");
    let mut link = oracle::oracle().link();
    link.arg("-std=c++20");
    for obj in &objs {
        link.arg(obj);
    }
    let out = link.arg("-o").arg(&bin).output().unwrap();
    assert!(
        out.status.success(),
        "{tag}: link post-image against provider failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let status = proc::program(&bin).status().unwrap();
    assert_eq!(status.code(), Some(0), "{tag}: linked binary returned {status}");
}

fn run_verify_report(tag: &str, outcome: &RunOutcome) -> Value {
    let root: &Path = &outcome.root;
    let src = root.join("src");
    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", verify_store.clone()),
        ("--owned", src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let ov_id = Digest::from_hex(get_str(&outcome.summary, "overlay").unwrap()).unwrap();
    wp343_publish_overlay(&root.join("store"), &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&outcome.summary, "units") else {
        panic!("{tag}: units");
    };
    let ids: Vec<_> = units.iter().map(|u| get_str(u, "observer").unwrap()).collect();
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let report_path = root.join("verify-report.json");
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store),
        ("--declared", root.join("declared.decl")),
        ("--harness-selection", selection),
        ("--report", report_path.clone()),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    json::parse(&fs::read(&report_path).unwrap()).unwrap()
}

fn verify_run(tag: &str, outcome: &RunOutcome) {
    let report = run_verify_report(tag, outcome);
    wp343_verified(tag, &report, &outcome.patch);
}

fn has_linkage_pin(pins: &[String], entity_substr: &str) -> bool {
    pins.iter().any(|p| {
        let has_site = p.lines().any(|l| {
            l.starts_with("site\t")
                && l.contains("\tlinkage_identity\t")
                && l.contains(entity_substr)
        });
        let has_pin = p.lines().any(|l| l.starts_with("pin\t") && l.contains("linkage_identity"));
        has_site && has_pin
    })
}

const BITMASK_HEADER: &str = "\
#include <cstdint>
#include <type_traits>
#define LLVM_MARK_AS_BITMASK_ENUM(LargestValue) \\
  LLVM_BITMASK_LARGEST_ENUMERATOR = LargestValue
#define LLVM_DECLARE_ENUM_AS_BITMASK(Enum, LargestValue) \\
  template <> struct is_bitmask_enum<Enum> : std::true_type {}; \\
  template <> struct largest_bitmask_enum_bit<Enum> { \\
    static constexpr std::underlying_type_t<Enum> value = LargestValue; \\
  }
#define LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE() \\
  using ::legacy::BitmaskEnumDetail::operator~; \\
  using ::legacy::BitmaskEnumDetail::operator|; \\
  using ::legacy::BitmaskEnumDetail::operator&; \\
  using ::legacy::BitmaskEnumDetail::operator^; \\
  using ::legacy::BitmaskEnumDetail::operator|=; \\
  using ::legacy::BitmaskEnumDetail::operator&=; \\
  using ::legacy::BitmaskEnumDetail::operator^=; \\
  using ::legacy::BitmaskEnumDetail::any
namespace legacy {
template <typename E, typename Enable = void>
struct is_bitmask_enum : std::false_type {};
template <typename E>
struct is_bitmask_enum<
    E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>>
    : std::true_type {};
template <typename E, typename Enable = void> struct largest_bitmask_enum_bit;
template <typename E>
struct largest_bitmask_enum_bit<
    E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>> {
  using UnderlyingTy = std::underlying_type_t<E>;
  static constexpr UnderlyingTy value =
      static_cast<UnderlyingTy>(E::LLVM_BITMASK_LARGEST_ENUMERATOR);
};
constexpr std::uint64_t NextPowerOf2(std::uint64_t A) {
  A |= (A >> 1); A |= (A >> 2); A |= (A >> 4); A |= (A >> 8); A |= (A >> 16); A |= (A >> 32);
  return A + 1;
}
namespace BitmaskEnumDetail {
template <typename E> constexpr std::underlying_type_t<E> Mask() {
  return NextPowerOf2(largest_bitmask_enum_bit<E>::value) - 1;
}
template <typename E> constexpr std::underlying_type_t<E> Underlying(E Val) {
  return static_cast<std::underlying_type_t<E>>(Val);
}
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
constexpr bool any(E Val) { return Val != static_cast<E>(0); }
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
constexpr E operator~(E Val) { return static_cast<E>(~Underlying(Val) & Mask<E>()); }
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
constexpr E operator|(E LHS, E RHS) { return static_cast<E>(Underlying(LHS) | Underlying(RHS)); }
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
constexpr E operator&(E LHS, E RHS) { return static_cast<E>(Underlying(LHS) & Underlying(RHS)); }
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
constexpr E operator^(E LHS, E RHS) { return static_cast<E>(Underlying(LHS) ^ Underlying(RHS)); }
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
E &operator|=(E &LHS, E RHS) { LHS = LHS | RHS; return LHS; }
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
E &operator&=(E &LHS, E RHS) { LHS = LHS & RHS; return LHS; }
template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>>
E &operator^=(E &LHS, E RHS) { LHS = LHS ^ RHS; return LHS; }
} // namespace BitmaskEnumDetail
LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();
} // namespace legacy
";

const FP_HEADER: &str = "\
#include \"bm.h\"
namespace legacy {
enum FPClassTest : unsigned {
  fcNone = 0,
  fcSNan = 0x0001,
  fcQNan = 0x0002,
  fcPosInf = 0x0200,
  fcNan = fcSNan | fcQNan,
};
LLVM_DECLARE_ENUM_AS_BITMASK(FPClassTest, fcPosInf);
FPClassTest fneg(FPClassTest Mask);
enum class Flags : unsigned { A = 1, B = 2, LLVM_MARK_AS_BITMASK_ENUM(B) };
inline int independent_helper() { return 0; }
}
";

const FP_CLIENT: &str = "\
#include \"fp.h\"
int main() {
  auto t = legacy::fcNan | legacy::fcPosInf;
  t &= ~legacy::fcSNan;
  auto f = legacy::Flags::A | legacy::Flags::B;
  return any(t) && any(f) && legacy::fneg(t) == t ? legacy::independent_helper() : 1;
}
";

const FP_PROVIDER: &str = "\
#include \"fp.h\"
namespace legacy {
FPClassTest fneg(FPClassTest Mask) { return Mask; }
}
";

/// Hosted failing bitmask shape: `legacy::fneg(FPClassTest)` is declared-only
/// (provider absent from CDB). The guard pins `FPClassTest` via
/// `linkage_identity` so the post-image links against the pre-image
/// `provider.o` and verifies cleanly, while unrelated entities still move.
#[test]
fn s2_linkage_bitmask_unseen_provider_pins_enum_and_links() {
    let tag = "s2-linkage-bitmask-unseen";
    let out = run_s2_case(
        tag,
        &[("bm.h", BITMASK_HEADER), ("fp.h", FP_HEADER), ("m.cpp", FP_CLIENT)],
        &["m.cpp"],
    );
    assert!(has_linkage_pin(&out.pins, "legacy::FPClassTest"), "{tag}: {:?}", out.pins);
    assert!(
        out.patch.contains("acme::independent_helper()"),
        "{tag}: unrelated helper should still move:\n{}",
        out.patch
    );
    link_and_run_with_provider(tag, &out.root, &["m.cpp"], Some(("provider.cpp", FP_PROVIDER)));
    verify_run(tag, &out);
}

/// Positive control: when `provider.cpp` IS in the closed world, `fneg` is
/// defined, so no `linkage_identity` pin fires and `FPClassTest`, `fneg`,
/// `Flags`, and the M4 macro body all move cleanly.
#[test]
fn s2_linkage_defined_provider_in_closed_world_moves_both_and_links() {
    let tag = "s2-linkage-bitmask-defined";
    let out = run_s2_case(
        tag,
        &[
            ("bm.h", BITMASK_HEADER),
            ("fp.h", FP_HEADER),
            ("m.cpp", FP_CLIENT),
            ("provider.cpp", FP_PROVIDER),
        ],
        &["m.cpp", "provider.cpp"],
    );
    assert!(!has_linkage_pin(&out.pins, ""), "{tag}: unexpected pin: {:?}", out.pins);
    assert!(out.patch.contains("acme::fneg"), "{tag}: fneg should move:\n{}", out.patch);
    assert!(
        out.patch.contains("using ::acme::BitmaskEnumDetail::operator|;"),
        "{tag}: M4 macro body should move:\n{}",
        out.patch
    );
    link_and_run_with_provider(tag, &out.root, &["m.cpp", "provider.cpp"], None);
    verify_run(tag, &out);
}

/// Typedef/alias indirection: `void handle(ModeAlias)` where `ModeAlias` is a
/// type alias for `Mode`. Kiln's canonical parameter key catches `Mode` through
/// the alias and pins it so linking against the unseen provider succeeds.
#[test]
fn s2_linkage_typedef_indirection_pins_underlying_type_and_links() {
    let tag = "s2-linkage-typedef-indirection";
    let h = "\
namespace legacy {
enum class Mode : unsigned { A = 1, B = 2 };
using ModeAlias = Mode;
int handle(ModeAlias m);
inline int moves() { return 7; }
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::handle(legacy::Mode::A) - legacy::moves(); }
";
    let provider = "\
#include \"h.h\"
namespace legacy {
int handle(ModeAlias m) { return m == Mode::A ? 7 : 0; }
}
";
    let out = run_s2_case(tag, &[("h.h", h), ("m.cpp", m)], &["m.cpp"]);
    assert!(has_linkage_pin(&out.pins, "legacy::Mode"), "{tag}: {:?}", out.pins);
    assert!(out.patch.contains("acme::moves()"), "{tag}:\n{}", out.patch);
    link_and_run_with_provider(tag, &out.root, &["m.cpp"], Some(("provider.cpp", provider)));
    verify_run(tag, &out);
}

/// Unseen class-member provider: `legacy::Box::put(legacy::Tag)` holds `Box`
/// via `S2:declared_only`, and `linkage_identity` pins `Tag` so `m.o` still
/// links against the pre-image `provider.o`.
#[test]
fn s2_linkage_class_member_unseen_provider_pins_param_and_links() {
    let tag = "s2-linkage-class-member";
    let h = "\
namespace legacy {
struct Tag { int v; };
struct Box { int put(Tag t) const; };
inline int moves() { return 5; }
}
";
    let m = "\
#include \"h.h\"
int main() {
  legacy::Box b;
  return b.put(legacy::Tag{5}) - legacy::moves();
}
";
    let provider = "\
#include \"h.h\"
namespace legacy {
int Box::put(Tag t) const { return t.v; }
}
";
    let out = run_s2_case(tag, &[("h.h", h), ("m.cpp", m)], &["m.cpp"]);
    assert!(has_linkage_pin(&out.pins, "legacy::Tag"), "{tag}: {:?}", out.pins);
    assert!(out.patch.contains("acme::moves()"), "{tag}:\n{}", out.patch);
    link_and_run_with_provider(tag, &out.root, &["m.cpp"], Some(("provider.cpp", provider)));
    verify_run(tag, &out);
}

/// Explicit function-template specialization with an unseen provider:
/// `template<> int score<Key>(Key)` encodes `Key` in its mangled name, so
/// `linkage_identity` pins `Key`.
#[test]
fn s2_linkage_explicit_template_spec_unseen_provider_pins_arg_and_links() {
    let tag = "s2-linkage-explicit-spec";
    let h = "\
namespace legacy {
struct Key { int v; };
template <class T> int score(T);
template <> int score<Key>(Key);
inline int moves() { return 3; }
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::score(legacy::Key{3}) - legacy::moves(); }
";
    let provider = "\
#include \"h.h\"
namespace legacy {
template <> int score<Key>(Key k) { return k.v; }
}
";
    let out = run_s2_case(tag, &[("h.h", h), ("m.cpp", m)], &["m.cpp"]);
    assert!(has_linkage_pin(&out.pins, "legacy::Key"), "{tag}: {:?}", out.pins);
    assert!(out.patch.contains("acme::moves()"), "{tag}:\n{}", out.patch);
    link_and_run_with_provider(tag, &out.root, &["m.cpp"], Some(("provider.cpp", provider)));
    verify_run(tag, &out);
}

/// Positive control: an `extern "C"` declared-only function is unmangled, so
/// moving its parameter type does not change its symbol and must NOT pin.
#[test]
fn s2_linkage_extern_c_unseen_provider_allows_param_to_move_and_links() {
    let tag = "s2-linkage-extern-c";
    let h = "\
namespace legacy {
enum class Code : int { Ok = 0 };
extern \"C\" int check_code(Code c);
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::check_code(legacy::Code::Ok); }
";
    let provider = "\
#include \"h.h\"
extern \"C\" int check_code(legacy::Code c) { return static_cast<int>(c); }
";
    let out = run_s2_case(tag, &[("h.h", h), ("m.cpp", m)], &["m.cpp"]);
    assert!(!has_linkage_pin(&out.pins, ""), "{tag}: unexpected pin: {:?}", out.pins);
    assert!(out.patch.contains("acme::Code::Ok"), "{tag}:\n{}", out.patch);
    link_and_run_with_provider(tag, &out.root, &["m.cpp"], Some(("provider.cpp", provider)));
    let report = run_verify_report(tag, &out);
    let obs = get_field(&report, "observers").unwrap();
    assert_eq!(get_u64(obs, "verified"), Some(1), "{tag}: {report:?}");
    let findings = get_field(&report, "findings").unwrap();
    assert_eq!(get_u64(findings, "total"), Some(0), "{tag}: {report:?}");
}

/// Positive control: an `S2:declared_only` function whose signature mentions no
/// moving types must not pin unrelated movers in the same TU.
#[test]
fn s2_linkage_unrelated_s2_function_does_not_pin_movers() {
    let tag = "s2-linkage-unrelated-s2";
    let h = "\
namespace legacy {
int unseen_plain(int x);
struct Movable { int v; };
inline int use_m(Movable m) { return m.v; }
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::unseen_plain(3) - legacy::use_m(legacy::Movable{3}); }
";
    let provider = "\
#include \"h.h\"
namespace legacy {
int unseen_plain(int x) { return x; }
}
";
    let out = run_s2_case(tag, &[("h.h", h), ("m.cpp", m)], &["m.cpp"]);
    assert!(!has_linkage_pin(&out.pins, ""), "{tag}: unexpected pin: {:?}", out.pins);
    assert!(out.patch.contains("acme::Movable"), "{tag}:\n{}", out.patch);
    assert!(out.patch.contains("acme::use_m"), "{tag}:\n{}", out.patch);
    link_and_run_with_provider(tag, &out.root, &["m.cpp"], Some(("provider.cpp", provider)));
    verify_run(tag, &out);
}
