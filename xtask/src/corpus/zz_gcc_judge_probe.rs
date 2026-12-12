//! Review probes for the GCC judge (WP-427). Each test states what it expects;
//! a failing test is the finding.

use super::*;

/// A sound plan's refused unit that clang rejects is a run error today
/// (`a complete plan classified clang-rejected ... as refused`), because
/// `classify_unit` keeps it `Refused`. With GCC on, the same unit must stay
/// `Refused` (so the guard still fires) whatever GCC says.
#[test]
fn zz_gcc_verdict_keeps_clang_refused_guard() {
    let reasons = vec!["some_refusal".to_owned()];
    let clang = ClangVerdict::Rejected { detail: "error: x".to_owned() };
    let verify = VerifyVerdict::Rejected { cause: "binding".to_owned() };
    let ev = UnitEvidence {
        edited: true,
        final_map_failed: false,
        frozen: false,
        frozen_map_cause: None,
        round0_status: "ok",
        refusal_reasons: &reasons,
        clang: Some(&clang),
        verify: Some(&verify),
    };
    assert_eq!(classify_unit(&ev).0, UnitOutcome::Refused);
    for gcc in [
        GccVerdict::Accepted,
        GccVerdict::Rejected("error: y".to_owned()),
        GccVerdict::BaselineFailed("error: z".to_owned()),
    ] {
        assert_eq!(
            classify_compilers(&ev, Some(&gcc)).0,
            UnitOutcome::Refused,
            "GCC verdict {gcc:?} hides the clang-rejected refused unit from the sound-plan guard"
        );
    }
}

/// A unit clang rejects after the edit (verify rejected, no refusal) is
/// `clang_rejected`. A GCC pre-image failure must not relabel it.
#[test]
fn zz_gcc_baseline_failure_keeps_clang_rejected() {
    let clang = ClangVerdict::Rejected { detail: "error: x".to_owned() };
    let verify = VerifyVerdict::Rejected { cause: "binding".to_owned() };
    let ev = UnitEvidence {
        edited: true,
        final_map_failed: false,
        frozen: false,
        frozen_map_cause: None,
        round0_status: "ok",
        refusal_reasons: &[],
        clang: Some(&clang),
        verify: Some(&verify),
    };
    assert_eq!(classify_unit(&ev).0, UnitOutcome::ClangRejected);
    let gcc = GccVerdict::BaselineFailed("error: z".to_owned());
    assert_eq!(classify_compilers(&ev, Some(&gcc)).0, UnitOutcome::ClangRejected);
}

/// A response file (`@file`) carrying `-I<source>` must not leave GCC reading
/// the original header: either it is expanded and mapped, or the judge refuses.
#[test]
fn zz_gcc_response_file_include_reaches_the_patched_header() {
    let path = std::env::var_os("PATH");
    let Ok(gcc) = corpus::find_tool("g++", path.as_deref()) else { return };
    let scratch =
        crate::case_scratch::Scratch::in_absolute_test_root_or_temp("zz-gcc-rsp", "").unwrap();
    let work = scratch.path().canonicalize().unwrap();
    let source = work.join("src");
    let inc = source.join("inc");
    let build = work.join("build");
    fs::create_dir_all(&inc).unwrap();
    fs::create_dir_all(&build).unwrap();
    let main = source.join("main.cpp");
    let header = inc.join("lookup.h");
    let post = work.join("after.h");
    let file = |call: &str| {
        format!(
            "template<class T> struct Base {{ int f(); }};\n\
             template<class T> struct Derived : Base<T> {{ int g() {{ return {call}; }} }};\n\
             template struct Derived<int>;\n"
        )
    };
    fs::write(&main, "#include <lookup.h>\n").unwrap();
    fs::write(&header, file("this->f()")).unwrap();
    fs::write(&post, file("f()")).unwrap();
    let rsp = build.join("includes.rsp");
    fs::write(&rsp, format!("-I{}\n", inc.display())).unwrap();
    let vfs = work.join("vfs.json");
    fs::write(
        &vfs,
        json::write_compact(&obj(vec![
            ("version", u64_val(0)),
            (
                "roots",
                Value::Array(vec![obj(vec![
                    ("type", Value::Str("directory".to_owned())),
                    ("name", Value::Str(inc.display().to_string())),
                    (
                        "contents",
                        Value::Array(vec![obj(vec![
                            ("type", Value::Str("file".to_owned())),
                            ("name", Value::Str("lookup.h".to_owned())),
                            ("external-contents", Value::Str(post.display().to_string())),
                        ])]),
                    ),
                ])]),
            ),
        ]))
        .unwrap(),
    )
    .unwrap();
    let image = gcc::Image::materialize(&source, &work.join("gcc-src"), &vfs).unwrap();
    let rsp_arg = format!("@{}", rsp.display());
    let job = CompilerJob {
        observer: "fixture".to_owned(),
        main: main.display().to_string(),
        compiler: gcc.clone(),
        command: slip_model::Command {
            directory: build.as_os_str().as_bytes().to_vec(),
            argv: [b"clang++".as_slice(), b"-std=c++17", rsp_arg.as_bytes(), main.as_os_str().as_bytes()]
                .map(<[u8]>::to_vec)
                .to_vec(),
            env: Vec::new(),
        },
    };
    let identity = judge::GccIdentity::probe(&gcc).unwrap();
    let concurrent = Mutex::new(ConcurrentRss::default());
    match run_one_gcc(&job, &identity, &image, &work, &concurrent) {
        Err(_) => {} // refusing the response file is fine
        Ok((result, _)) => assert!(
            matches!(&result.verdict, GccVerdict::Rejected(_)),
            "GCC judged the original header through the response file: {:?}",
            result.verdict
        ),
    }
}

/// Clang's judge requires each verdict run to report its own installation, so
/// a unit flag cannot make the identified driver use another one. A `-B<dir>`
/// in the unit's command makes g++ run `<dir>/cc1plus`; the verdict of that
/// run must be refused, not counted as GCC's.
#[test]
fn zz_gcc_unit_b_prefix_cannot_swap_the_compiler_proper() {
    let path = std::env::var_os("PATH");
    let Ok(gcc) = corpus::find_tool("g++", path.as_deref()) else { return };
    let scratch =
        crate::case_scratch::Scratch::in_absolute_test_root_or_temp("zz-gcc-b", "").unwrap();
    let work = scratch.path().canonicalize().unwrap();
    let source = work.join("src");
    let fake = work.join("fake");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&fake).unwrap();
    let cc1plus = fake.join("cc1plus");
    fs::write(&cc1plus, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&cc1plus, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let main = source.join("main.cpp");
    fs::write(&main, "#include \"bad.h\"\n").unwrap();
    fs::write(source.join("bad.h"), "int ok = 0;\n").unwrap();
    let post = work.join("after.h");
    fs::write(&post, "int ok = \"not an int\";\n").unwrap();
    let vfs = work.join("vfs.json");
    fs::write(
        &vfs,
        json::write_compact(&obj(vec![
            ("version", u64_val(0)),
            (
                "roots",
                Value::Array(vec![obj(vec![
                    ("type", Value::Str("directory".to_owned())),
                    ("name", Value::Str(source.display().to_string())),
                    (
                        "contents",
                        Value::Array(vec![obj(vec![
                            ("type", Value::Str("file".to_owned())),
                            ("name", Value::Str("bad.h".to_owned())),
                            ("external-contents", Value::Str(post.display().to_string())),
                        ])]),
                    ),
                ])]),
            ),
        ]))
        .unwrap(),
    )
    .unwrap();
    let image = gcc::Image::materialize(&source, &work.join("gcc-src"), &vfs).unwrap();
    let b_arg = format!("-B{}/", fake.display());
    let job = CompilerJob {
        observer: "fixture".to_owned(),
        main: main.display().to_string(),
        compiler: gcc.clone(),
        command: slip_model::Command {
            directory: source.as_os_str().as_bytes().to_vec(),
            argv: [b"clang++".as_slice(), b_arg.as_bytes(), main.as_os_str().as_bytes()]
                .map(<[u8]>::to_vec)
                .to_vec(),
            env: Vec::new(),
        },
    };
    let identity = judge::GccIdentity::probe(&gcc).unwrap();
    let concurrent = Mutex::new(ConcurrentRss::default());
    match run_one_gcc(&job, &identity, &image, &work, &concurrent) {
        Err(_) => {}
        Ok((result, _)) => assert!(
            !matches!(result.verdict, GccVerdict::Accepted),
            "a -B prefix cc1plus that exits 0 was counted as GCC accepting the post-image"
        ),
    }
}
