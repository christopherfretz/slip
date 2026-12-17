//! WP-453. A retained declaration is a contract with an unchanged object.
//! Exercise the actual linker as well as the planner and verifier.
use super::*;

const DECL: &str = "namespace legacy { enum FPClassTest { A }; FPClassTest fneg(FPClassTest); }\n";
const BODY: &str = "namespace legacy { FPClassTest fneg(FPClassTest x) { return x; } }\n";
const CLIENT: &str = "int main() { return legacy::fneg(legacy::A); }\n";

fn migrate(dir: &Path, files: &[&str]) -> String {
    let cdb = write_cdb(dir, oracle::oracle().as_command_word(), files);
    let mut args =
        os(&["migrate", "run", "--closed-world", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", dir),
        ("--store", &dir.join("store")),
        ("--patch", &dir.join("patch")),
        ("--vfs", &dir.join("vfs.json")),
        ("--declared", &dir.join("out.decl")),
        ("--summary", &dir.join("summary.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    // The unseen provider is an owned source outside the database. Declare
    // it outside the claim so the owned-closure check does not refuse first.
    let provider = dir.join("provider.cpp");
    if provider.is_file() && !files.contains(&"provider.cpp") {
        args.extend(["--unobserved".into(), provider.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    fs::read_to_string(dir.join("patch")).unwrap()
}

fn compile(dir: &Path, args: &[&str]) {
    let mut clang =
        if args.contains(&"-c") { oracle::oracle().compile() } else { oracle::oracle().link() };
    let result = clang.current_dir(dir).arg("-std=c++20").args(args).output().unwrap();
    assert!(result.status.success(), "{args:?} {}", String::from_utf8_lossy(&result.stderr));
}

#[test]
fn wp453_hidden_provider_pins_type_and_still_links() {
    let root = test_root("wp453-outside");
    let dir = root.as_ref();
    fs::write(dir.join("api.h"), DECL).unwrap();
    fs::write(dir.join("client.cpp"), format!("#include \"api.h\"\n{CLIENT}")).unwrap();
    fs::write(dir.join("provider.cpp"), format!("#include \"api.h\"\n{BODY}")).unwrap();
    compile(dir, &["-c", "provider.cpp", "-o", "provider.o"]);
    let patch = migrate(dir, &["client.cpp"]);
    let pins = fs::read_to_string(dir.join("store/pins-explain.1")).unwrap();
    assert!(pins.contains("abi_linkage"), "{pins}\n{patch}");
    let evidence = fs::read_to_string(dir.join("store/abi-explain.1")).unwrap();
    assert!(evidence.contains("no definition in closed world"), "{evidence}");
    assert!(!patch.contains("acme"), "{patch}");
    compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.o", "-o", "client"]);
}

/// WP-453 release rule. The #269 shape without the call: no command of
/// the closed world defines or ODR-uses `fneg`, so its changed name binds
/// no object here. It moves with its parameter type instead of pinning it.
/// The client still links, alone and next to the unchanged provider
/// object that nothing in the closed world refers to.
#[test]
fn wp453_unreferenced_declaration_without_definition_releases_type() {
    let root = test_root("wp453-released");
    let dir = root.as_ref();
    fs::write(dir.join("api.h"), DECL).unwrap();
    let client = "#include \"api.h\"\nint main() { return legacy::A; }\n";
    fs::write(dir.join("client.cpp"), client).unwrap();
    fs::write(dir.join("provider.cpp"), format!("#include \"api.h\"\n{BODY}")).unwrap();
    compile(dir, &["-c", "provider.cpp", "-o", "provider.o"]);
    let patch = migrate(dir, &["client.cpp"]);
    let evidence = fs::read_to_string(dir.join("store/abi-explain.1")).unwrap();
    assert!(evidence.is_empty(), "{evidence}\n{patch}");
    let pins = fs::read_to_string(dir.join("store/pins-explain.1")).unwrap();
    assert!(!pins.contains("abi_linkage"), "{pins}\n{patch}");
    assert!(patch.contains("namespace acme"), "{patch}");
    assert!(
        patch
            .contains("+namespace acme { enum FPClassTest { A }; FPClassTest fneg(FPClassTest); }"),
        "{patch}"
    );
    assert!(patch.contains("+int main() { return acme::A; }"), "{patch}");
    compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "-o", "client"]);
    compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.o", "-o", "linked"]);
}

#[test]
fn wp453_visible_provider_renames_with_the_client_and_links() {
    let root = test_root("wp453-inside");
    let dir = root.as_ref();
    fs::write(dir.join("api.h"), DECL).unwrap();
    fs::write(dir.join("client.cpp"), format!("#include \"api.h\"\n{CLIENT}")).unwrap();
    fs::write(dir.join("provider.cpp"), format!("#include \"api.h\"\n{BODY}")).unwrap();
    // A present provider never excuses a missing compile, even with the
    // closed-world flag. The next complete run must clear stale witnesses.
    let incomplete = migrate(dir, &["client.cpp", "provider.cpp", "missing.cpp"]);
    let evidence = dir.join("store/abi-explain.1");
    assert!(!incomplete.contains("acme"), "{incomplete}");
    assert!(fs::read_to_string(&evidence).unwrap().contains("incomplete observer selection"));
    let patch = migrate(dir, &["client.cpp", "provider.cpp"]);
    assert!(fs::read(evidence).unwrap().is_empty());
    assert!(patch.contains("namespace acme") && patch.contains("acme::fneg"), "{patch}");
    compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.cpp", "-o", "client"]);
}

#[test]
fn wp453_verifier_rejects_an_injected_external_signature_change() {
    let root = test_root("wp453-verify");
    let pre = root.join("pre");
    let post = root.join("post");
    fs::create_dir(&pre).unwrap();
    fs::create_dir(&post).unwrap();
    // The provider is real and readable but deliberately absent from the DB.
    fs::write(pre.join("provider.cpp"), format!("{DECL}{BODY}")).unwrap();
    compile(&pre, &["-c", "provider.cpp", "-o", "provider.o"]);
    fs::write(pre.join("client.cpp"), format!("{DECL}{CLIENT}")).unwrap();
    compile(&pre, &["client.cpp", "provider.o", "-o", "original"]);
    fs::write(post.join("client.cpp"),"namespace acme { enum FPClassTest { A }; } namespace legacy { acme::FPClassTest fneg(acme::FPClassTest); }\nint main(){return legacy::fneg(acme::A);}\n").unwrap();
    let broken = oracle::oracle()
        .link()
        .current_dir(&post)
        .args(["-std=c++20", "client.cpp", "../pre/provider.o", "-o", "broken"])
        .output()
        .unwrap();
    let diagnostic = String::from_utf8_lossy(&broken.stderr);
    assert!(!broken.status.success() && diagnostic.contains("fneg"), "{diagnostic}");
    let cdb = write_cdb(&pre, oracle::oracle().as_command_word(), &["client.cpp"]);
    let store = root.join("store");
    let run = |args: &[&str], code| {
        let mut words = os(args);
        words.extend(["--store".into(), store.as_os_str().into()]);
        let (actual, out, err) = run_slip_env(&words, None);
        assert_eq!(actual, code, "{args:?} {out}\n{err}");
        out
    };
    let from = pre.to_str().unwrap();
    let to = post.to_str().unwrap();
    let out = run(&["parse", "--db", cdb.to_str().unwrap(), "--owned", from, "-j", "1"], 0);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    let units = run(&["units", "--plan", plan, "--name", "legacy::fneg", "--fields"], 0);
    let key = units.split('\t').next().unwrap();
    assert_eq!(key.len(), 64, "{units}");
    let text = root.join("rules");
    fs::write(&text, format!("relocate legacy => :: acme\nstayer @{key}\nenumerate\n")).unwrap();
    let decl = root.join("decl");
    let declared = decl.to_str().unwrap();
    run(
        &[
            "declare",
            "--plan",
            plan,
            "--from",
            text.to_str().unwrap(),
            "--out",
            declared,
            "--owned",
            from,
            "--root",
            from,
            "--post",
            to,
        ],
        0,
    );
    let report = root.join("report.json");
    run(
        &[
            "verify",
            "--plan",
            plan,
            "--round",
            "453",
            "--declared",
            declared,
            "--root",
            from,
            "--post",
            to,
            "--report",
            report.to_str().unwrap(),
            "-j",
            "1",
        ],
        1,
    );
    let doc = json::parse(&fs::read(report).unwrap()).unwrap();
    assert!(
        doc.get("abi_findings")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .any(|r| r.as_str().unwrap().contains("no definition in closed world")),
        "{doc:?}"
    );
}

/// WP-453. The semantic selection cannot hide an inline provider. The
/// selected command alone has a perfectly consistent rebuilt definition.
#[test]
fn wp453_unselected_provider_cannot_hide_a_mixed_transition() {
    let root = test_root("wp453-coverage");
    let pre = root.join("pre");
    let post = root.join("post");
    fs::create_dir(&pre).unwrap();
    fs::create_dir(&post).unwrap();
    let old = "namespace legacy { inline int shared() { return 42; } }\n";
    let new = "namespace acme { inline int shared() { return 42; } }\n";
    fs::write(pre.join("client.cpp"), old).unwrap();
    fs::write(pre.join("provider.cpp"), old).unwrap();
    fs::write(post.join("client.cpp"), new).unwrap();
    fs::write(post.join("provider.cpp"), old).unwrap();
    let cdb = write_cdb(&pre, oracle::oracle().as_command_word(), &["client.cpp", "provider.cpp"]);
    let store = root.join("store");
    let run = |args: &[&str], code| {
        let mut words = os(args);
        words.extend(["--store".into(), store.as_os_str().into()]);
        let (actual, out, err) = run_slip_env(&words, None);
        assert_eq!(actual, code, "{args:?} {out}\n{err}");
        out
    };
    let from = pre.to_str().unwrap();
    let to = post.to_str().unwrap();
    let out = run(&["parse", "--db", cdb.to_str().unwrap(), "--owned", from, "-j", "1"], 0);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    let text = root.join("rules");
    fs::write(&text, "relocate legacy => :: acme\nenumerate\n").unwrap();
    let decl = root.join("decl");
    let declared = decl.to_str().unwrap();
    run(
        &[
            "declare",
            "--plan",
            plan,
            "--from",
            text.to_str().unwrap(),
            "--out",
            declared,
            "--owned",
            from,
            "--root",
            from,
            "--post",
            to,
        ],
        0,
    );
    let report = root.join("report.json");
    for (round, body, reason) in [
        ("1", old, "inconsistent linkage-name transition"),
        ("2", new, "unverified observer reads a changed input"),
    ] {
        fs::write(post.join("provider.cpp"), body).unwrap();
        run(
            &[
                "verify",
                "--plan",
                plan,
                "--only",
                "client.cpp",
                "--round",
                round,
                "--declared",
                declared,
                "--root",
                from,
                "--post",
                to,
                "--report",
                report.to_str().unwrap(),
                "-j",
                "1",
            ],
            1,
        );
        let doc = fs::read_to_string(&report).unwrap();
        assert!(doc.contains(reason), "{doc}");
    }
}

/// WP-453, G-1 (formerly ignored in `relocate_fold`). The raw fold can move
/// X. The ABI ledger must hold it before the image reaches the client.
#[test]
fn wp453_g1_signature_mentions_stay() {
    let shapes: [(&str, &str, &str); 6] = [
        (
            "in_from_declared_only",
            "namespace legacy { struct X { int v; }; int g(X); }\n",
            "#include \"h.h\"\nint f() { return legacy::g(legacy::X{1}); }\n",
        ),
        (
            "in_from_static_member",
            "namespace legacy { struct X { int v; }; struct K { static int take(X); }; }\n",
            "#include \"h.h\"\nint f() { return legacy::K::take(legacy::X{1}); }\n",
        ),
        (
            "global_fn",
            "namespace legacy { struct X { int v; }; }\nvoid g(legacy::X);\n",
            "#include \"h.h\"\nint f() { g(legacy::X{1}); return 0; }\n",
        ),
        (
            "other_extern_template",
            "namespace legacy { struct X { int v; }; }\nnamespace other { template <class T> \
             struct V { int h() { return 1; } }; extern template struct V<legacy::X>; }\n",
            "#include \"h.h\"\nint f() { other::V<legacy::X> v; return v.h(); }\n",
        ),
        (
            "member_of_other_class",
            "namespace legacy { struct X { int v; }; }\n\
             struct O { static int take(const legacy::X &); };\n",
            "#include \"h.h\"\nint f() { return O::take(legacy::X{1}); }\n",
        ),
        (
            "extern_template_static_data",
            "namespace legacy { struct X { int v; }; }\n\
             template <class T> struct W { static int n; };\nextern template struct W<legacy::X>;\n",
            "#include \"h.h\"\nint f() { return W<legacy::X>::n; }\n",
        ),
    ];
    for (tag, h, u) in shapes {
        let root = test_root(&format!("g1-{tag}"));
        let dir = root.as_ref();
        fs::write(dir.join("h.h"), h).unwrap();
        fs::write(dir.join("u.cpp"), u).unwrap();
        let patch = migrate(dir, &["u.cpp"]);
        let evidence = fs::read_to_string(dir.join("store/abi-explain.1")).unwrap();
        assert!(evidence.contains("no definition in closed world"), "{tag}: {evidence}");
        assert!(patch.is_empty(), "{tag}: {patch}");
    }
}

/// WP-453. A C signature and an ordinary return type do not change
/// either external name. The same planner must let X move.
#[test]
fn wp453_g1_unmangled_mentions_move() {
    for (tag, h, u) in [
        (
            "return_type",
            "namespace legacy { struct X { int v; }; }\nlegacy::X *mk();\n",
            "#include \"h.h\"\nint f() { return mk()->v; }\n",
        ),
        (
            "extern_c",
            "namespace legacy { struct X { int v; }; }\nextern \"C\" void cg(legacy::X *);\n",
            "#include \"h.h\"\nint f() { cg(nullptr); return 0; }\n",
        ),
    ] {
        let root = test_root(&format!("g1-{tag}"));
        let dir = root.as_ref();
        fs::write(dir.join("h.h"), h).unwrap();
        fs::write(dir.join("u.cpp"), u).unwrap();
        let patch = migrate(dir, &["u.cpp"]);
        let evidence = fs::read_to_string(dir.join("store/abi-explain.1")).unwrap();
        assert!(evidence.is_empty(), "{tag}: {evidence}");
        assert!(patch.contains("namespace acme"), "{tag}: {patch}");
    }
}

/// WP-453. A 2-TU migration where TU 1 carries an uncertified `Identity`
/// symbol (`MAX_DEPTH` overflow on an unrelated nested template) with no
/// edited inputs, while TU 2 moves `legacy::ok` -> `acme::ok`. Skipping ABI
/// replay for byte-identical untouched observers lets TU 2 move without
/// `pin_none`.
#[test]
fn wp453_untouched_uncertified_observer_does_not_poison_or_pin_none() {
    // A used bodiless local-class member (`Unknown(Invalid)`) yields an
    // uncertified `unavailable ABI set` with no dependency bound.
    let root = test_root("wp453-untouched-uncertified");
    let dir = root.as_ref();
    fs::write(
        dir.join("deep.cpp"),
        "inline void bad_local() {\n\
         struct L { void f(); };\n\
         L l;\n\
         l.f();\n\
         }\n",
    )
    .unwrap();
    fs::write(
        dir.join("move.cpp"),
        "namespace legacy { int ok() { return 7; } }\n\
         int use_ok() { return legacy::ok(); }\n",
    )
    .unwrap();
    let patch = migrate(dir, &["deep.cpp", "move.cpp"]);
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("namespace acme"), "{patch}");
    assert!(patch.contains("acme::ok()"), "{patch}");
    let plan = get_str(&summary, "plan").unwrap();
    let overlay = get_str(&summary, "overlay").unwrap();
    let mut parse_args = os(&["parse", "--plan", plan, "-j", "1"]);
    for (flag, path) in [("--owned", dir), ("--store", &dir.join("store"))] {
        parse_args.extend([flag.into(), path.into()]);
    }
    let (pcode, pout, perr) = run_slip_env(&parse_args, None);
    assert_eq!(pcode, 0, "parse failed: {pout}\n{perr}");
    let report = dir.join("verify-report.json");
    let mut verify_args =
        os(&["verify", "--plan", plan, "--round", "1", "--overlay", overlay, "-j", "1"]);
    for (flag, path) in [
        ("--store", &dir.join("store")),
        ("--declared", &dir.join("out.decl")),
        ("--report", &report),
    ] {
        verify_args.extend([flag.into(), path.into()]);
    }
    let (vcode, vout, verr) = run_slip_env(&verify_args, Some("1"));
    assert_eq!(vcode, 0, "verify --overlay failed: {vout}\n{verr}");
    let vreport = json::parse(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(get_str(&vreport, "verdict"), Some("verified"), "{vreport:?}");

    // Same uncertified TU when it ALSO reads an edited shared header: round 1
    // falls back to `local_movers` (pinning `shared`), round 2 skips the now
    // byte-identical observer, and `move.cpp` still completes with `refusal_free`.
    let root2 = test_root("wp453-edited-then-untouched-uncertified");
    let dir2 = root2.as_ref();
    fs::write(dir2.join("shared.h"), "namespace legacy { int shared() { return 1; } }\n").unwrap();
    fs::write(
        dir2.join("deep.cpp"),
        "#include \"shared.h\"\n\
         inline void bad_local() {\n\
         struct L { void f(); };\n\
         L l;\n\
         l.f();\n\
         }\n\
         int deep_use() { return legacy::shared(); }\n",
    )
    .unwrap();
    fs::write(
        dir2.join("move.cpp"),
        "namespace legacy { int ok() { return 7; } }\n\
         int use_ok() { return legacy::ok(); }\n",
    )
    .unwrap();
    let patch2 = migrate(dir2, &["deep.cpp", "move.cpp"]);
    let summary2 = json::parse(&fs::read(dir2.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary2, "stop_reason"), Some("refusal_free"), "{summary2:?}");
    assert!(patch2.contains("acme::ok()"), "{patch2}");
    let evidence2 = fs::read_to_string(dir2.join("store/abi-explain.1")).unwrap();
    assert!(evidence2.contains("unavailable ABI set Emission(Invalid)"), "{evidence2}");
}

/// WP-453. When an edited observer hits `unavailable ABI set` on a moving
/// entity (`W` with a non-trivial anonymous union), scoped pins hold only `W`
/// so an unrelated mover (`other`) in the same TU still moves.
#[test]
fn wp453_scoped_pin_on_unavailable_abi_set_keeps_unrelated_mover() {
    let root = test_root("wp453-scoped-pin");
    let dir = root.as_ref();
    fs::write(
        dir.join("u.cpp"),
        "struct NT { NT(){} NT(const NT&){} ~NT(){} int v; };\n\
         namespace legacy {\n\
         struct W { union { NT a; int x; }; };\n\
         int other() { return 7; }\n\
         int use(W *w) { return w->x + other(); }\n\
         }\n",
    )
    .unwrap();
    let patch = migrate(dir, &["u.cpp"]);
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let evidence = fs::read_to_string(dir.join("store/abi-explain.1")).unwrap();
    assert!(evidence.contains("unavailable ABI set Emission(AnonymousSubobject)"), "{evidence}");
    assert!(patch.contains("namespace acme"), "{patch}");
    assert!(patch.contains("int other()"), "{patch}");
}

/// WP-453. A declared-only function outside `--from` whose signature names a
/// moving type must pin that type when its provider is unseen so the
/// post-image still links against the pre-image provider object.
#[test]
fn wp453_outside_namespace_declared_only_takes_mover_links() {
    let root = test_root("wp453-outside-ns-mover");
    let dir = root.as_ref();
    fs::write(
        dir.join("h.h"),
        "namespace legacy {\n\
         struct Key { int v; };\n\
         inline int moves() { return 3; }\n\
         }\n\
         namespace other {\n\
         int take(legacy::Key k);\n\
         }\n",
    )
    .unwrap();
    fs::write(
        dir.join("client.cpp"),
        "#include \"h.h\"\n\
         int main() { return other::take(legacy::Key{3}) - legacy::moves(); }\n",
    )
    .unwrap();
    fs::write(
        dir.join("provider.cpp"),
        "#include \"h.h\"\n\
         namespace other {\n\
         int take(legacy::Key k) { return k.v; }\n\
         }\n",
    )
    .unwrap();
    compile(dir, &["-c", "provider.cpp", "-o", "provider.o"]);
    let patch = migrate(dir, &["client.cpp"]);
    assert!(patch.contains("acme::moves"), "{patch}");
    compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.o", "-o", "client"]);
    let status = proc::program(dir.join("client")).status().unwrap();
    assert_eq!(status.code(), Some(0));
}

/// WP-453. A staying derived class whose vtable/typeinfo lives in an unseen
/// provider references the base class's typeinfo under the pre-image name;
/// migrating the base while the derived provider is unseen must pin the base
/// so the post-image links against the pre-image provider object.
#[test]
fn wp453_typeinfo_of_moving_base_with_unseen_derived_provider_links() {
    let root = test_root("wp453-base-typeinfo");
    let dir = root.as_ref();
    fs::write(
        dir.join("h.h"),
        "namespace legacy {\n\
         struct Base { virtual int f() const; virtual ~Base() = default; };\n\
         struct Shape : Base { int f() const override; };\n\
         inline int moves() { return 3; }\n\
         }\n",
    )
    .unwrap();
    fs::write(
        dir.join("client.cpp"),
        "#include \"h.h\"\n\
         namespace legacy {\n\
         int Base::f() const { return 1; }\n\
         }\n\
         int main() {\n\
           legacy::Shape s;\n\
           legacy::Base &b = s;\n\
           return b.f() - legacy::moves() + (dynamic_cast<legacy::Shape *>(&b) ? 0 : 1);\n\
         }\n",
    )
    .unwrap();
    fs::write(
        dir.join("provider.cpp"),
        "#include \"h.h\"\n\
         namespace legacy {\n\
         int Shape::f() const { return 3; }\n\
         }\n",
    )
    .unwrap();
    compile(dir, &["-c", "provider.cpp", "-o", "provider.o"]);
    let patch = migrate(dir, &["client.cpp"]);
    assert!(patch.contains("acme::moves"), "{patch}");
    compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.o", "-o", "client"]);
    let status = proc::program(dir.join("client")).status().unwrap();
    assert_eq!(status.code(), Some(0));
}

/// WP-453. Shapes whose external name mentions a moving type only through a
/// template argument, with the definition in an unseen object: the planner must
/// pin the moving type so the post-image links and runs against the pre-image
/// provider object while unrelated movers still migrate.
#[test]
fn wp453_template_argument_shapes_link_against_unseen_provider() {
    let cases: [(&str, &str, &str, &str); 5] = [
        (
            "function_template_declared_only",
            "template <class T> int h(T);\n",
            "int main() { return h(legacy::X{3}) - legacy::moves(); }\n",
            "template <class T> int h(T t) { return t.v; }\ntemplate int h(legacy::X);\n",
        ),
        (
            "non_type_enum_argument",
            "template <legacy::E V> int nt();\n",
            "int main() { return nt<legacy::A>() - legacy::moves(); }\n",
            "template <legacy::E V> int nt() { return V; }\ntemplate int nt<legacy::A>();\n",
        ),
        (
            "variable_template",
            "template <class T> extern int vt;\n",
            "int main() { return vt<legacy::X> - legacy::moves(); }\n",
            "template <class T> int vt = 3;\ntemplate int vt<legacy::X>;\n",
        ),
        (
            "class_template_members_no_extern",
            "template <class T> struct W { static int k(); static int n; };\n",
            "int main() { return W<legacy::X>::k() + W<legacy::X>::n - legacy::moves(); }\n",
            "template <class T> int W<T>::k() { return 1; }\n\
             template <class T> int W<T>::n = 2;\ntemplate struct W<legacy::X>;\n",
        ),
        (
            "default_template_argument",
            "template <class T = legacy::X> struct D { static int k(); };\n",
            "int main() { return D<>::k() - legacy::moves(); }\n",
            "template <class T> int D<T>::k() { return 3; }\ntemplate struct D<>;\n",
        ),
    ];
    for (tag, decl, client, provider) in cases {
        let root = test_root(&format!("wp453-tpl-{tag}"));
        let dir = root.as_ref();
        let header = format!(
            "namespace legacy {{ struct X {{ int v; }}; enum E {{ A = 3 }}; \
             inline int moves() {{ return 3; }} }}\n{decl}"
        );
        fs::write(dir.join("h.h"), header).unwrap();
        fs::write(dir.join("client.cpp"), format!("#include \"h.h\"\n{client}")).unwrap();
        fs::write(dir.join("provider.cpp"), format!("#include \"h.h\"\n{provider}")).unwrap();
        compile(dir, &["-c", "provider.cpp", "-o", "provider.o"]);
        let patch = migrate(dir, &["client.cpp"]);
        assert!(patch.contains("acme::moves"), "{tag}: unrelated mover should migrate:\n{patch}");
        compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.o", "-o", "client"]);
        let status = proc::program(dir.join("client")).status().unwrap();
        assert_eq!(status.code(), Some(0), "{tag}: linked binary exited {status:?}\n{patch}");
    }
}

fn run_entity_relocate_verify(
    root: &Path,
    tag: &str,
    decl: &str,
    body: &str,
    units: &[&str],
    post_files: &[(&str, &str)],
    expect_code: i32,
) -> Value {
    let case = root.join(tag);
    let c_pre = case.join("pre");
    let c_post = case.join("post");
    fs::create_dir_all(&c_pre).unwrap();
    fs::create_dir_all(&c_post).unwrap();
    fs::write(
        c_pre.join("client.cpp"),
        format!("{decl}int main() {{ return legacy::g(legacy::X{{3}}); }}\n"),
    )
    .unwrap();
    if units.contains(&"provider.cpp") {
        fs::write(c_pre.join("provider.cpp"), format!("{decl}{body}")).unwrap();
    }
    for (name, content) in post_files {
        fs::write(c_post.join(name), content).unwrap();
    }
    let cdb = write_cdb(&c_pre, oracle::oracle().as_command_word(), units);
    let store = case.join("store");
    let run = |args: &[&str], expected| {
        let mut words = os(args);
        words.extend(["--store".into(), store.as_os_str().into()]);
        let (actual, out, err) = run_slip_env(&words, None);
        assert_eq!(actual, expected, "{tag} {args:?}: {out}\n{err}");
        out
    };
    let from = c_pre.to_str().unwrap();
    let to = c_post.to_str().unwrap();
    let out = run(&["parse", "--db", cdb.to_str().unwrap(), "--owned", from, "-j", "1"], 0);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().to_owned();
    let text = case.join("rules");
    fs::write(&text, "relocate legacy::X => ::=\n").unwrap();
    let declared = case.join("decl");
    let declared_s = declared.to_str().unwrap();
    run(
        &[
            "declare",
            "--plan",
            &plan,
            "--from",
            text.to_str().unwrap(),
            "--out",
            declared_s,
            "--owned",
            from,
            "--root",
            from,
            "--post",
            to,
        ],
        0,
    );
    let report = case.join("report.json");
    run(
        &[
            "verify",
            "--plan",
            &plan,
            "--round",
            "453",
            "--declared",
            declared_s,
            "--root",
            from,
            "--post",
            to,
            "--report",
            report.to_str().unwrap(),
            "-j",
            "1",
        ],
        expect_code,
    );
    json::parse(&fs::read(&report).unwrap()).unwrap()
}

/// WP-453. A single-entity relocation of a parameter type whose declared-only
/// function's provider is outside the closed world must be rejected by
/// `slip verify` (just like a namespace rule), while the same entity rule with
/// a visible closed-world provider verifies cleanly.
#[test]
fn wp453_verify_entity_relocate_of_parameter_type() {
    let root = test_root("wp453-entity-relocate");
    let pre = root.join("pre");
    let post = root.join("post");
    fs::create_dir(&pre).unwrap();
    fs::create_dir(&post).unwrap();
    let decl = "namespace legacy { struct X { int v; }; int g(X); }\n";
    let body = "namespace legacy { int g(X x) { return x.v - 3; } }\n";
    fs::write(pre.join("provider.cpp"), format!("{decl}{body}")).unwrap();
    compile(&pre, &["-c", "provider.cpp", "-o", "provider.o"]);
    fs::write(
        pre.join("client.cpp"),
        format!("{decl}int main() {{ return legacy::g(legacy::X{{3}}); }}\n"),
    )
    .unwrap();
    compile(&pre, &["client.cpp", "provider.o", "-o", "original"]);
    let post_client = "struct X { int v; };\nnamespace legacy { int g(::X); }\nint main() { return legacy::g(::X{3}); }\n";
    fs::write(post.join("client.cpp"), post_client).unwrap();
    let broken = oracle::oracle()
        .link()
        .current_dir(&post)
        .args(["-std=c++20", "client.cpp", "../pre/provider.o", "-o", "broken"])
        .output()
        .unwrap();
    assert!(!broken.status.success(), "post client must not link against the original provider");

    // Unseen provider: `verify` must reject with `no definition in closed world`.
    let rejected = run_entity_relocate_verify(
        &root,
        "unseen",
        decl,
        body,
        &["client.cpp"],
        &[("client.cpp", post_client)],
        1,
    );
    assert!(
        rejected
            .get("abi_findings")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .any(|r| r.as_str().unwrap().contains("no definition in closed world")),
        "{rejected:?}"
    );

    // Visible provider updated identically: `verify` must accept.
    let post_provider =
        "struct X { int v; };\nnamespace legacy { int g(::X); int g(::X x) { return x.v - 3; } }\n";
    let accepted = run_entity_relocate_verify(
        &root,
        "defined",
        decl,
        body,
        &["client.cpp", "provider.cpp"],
        &[("client.cpp", post_client), ("provider.cpp", post_provider)],
        0,
    );
    assert_eq!(get_str(&accepted, "verdict"), Some("verified"), "{accepted:?}");
}
