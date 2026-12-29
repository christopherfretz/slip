//! The resource headers (`spec/api.md` §2.1 rules 1 and 6, §2.2, §8.2;
//! work package WP-082): the embedded bytes, the resource directory, the
//! header check `transform-header`, and the headers under an ordinary C++26
//! compiler. Decisions: `spec/landed/api/WP-082.md`.

#[allow(dead_code, reason = "the header probe uses only the hostile-caller fixture")]
#[path = "../../../xtask/tests/common/build_env.rs"]
mod build_fixture;
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;
#[path = "../../../tests/common/executable.rs"]
mod executable;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_script::resource::{
    self, API_LEVEL, HEADERS, HeaderError, INTRINSICS_H, META_H, check_headers, resource_dir,
    write_to,
};

/// The repository's `resource/`.
fn repository_resource() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource")
}

/// A directory of its own under the crate's work root (`common::work_root()`,
/// `spec/harness.md` §11.5), removed on drop.
struct Scratch(case_scratch::Scratch);

impl Scratch {
    fn new(name: &str) -> Scratch {
        Scratch(
            case_scratch::Scratch::from_root(common::work_root, &format!("slip-header-{name}"))
                .unwrap(),
        )
    }
}

/// Written to the test's standard error directly, not through `eprintln!`,
/// so that the test harness does not capture it: the compiler used is visible
/// in every run.
fn say(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn bytes_of(p: &Path) -> Vec<u8> {
    p.as_os_str().as_encoded_bytes().to_vec()
}

// ----- test 1: embedding (§2.1 rule 1, §2.2, §8.2) ---------------------------

// The embedded bytes are the files under `resource/include/slip/`, their
// digests are the content digests of those files, and the API level is the
// value of `__slip_lib_meta`.
#[test]
fn s2_2_embedded_bytes_are_the_repository_files() {
    let dir = repository_resource().join("include/slip");
    assert_eq!(META_H, std::fs::read(dir.join("meta.h")).unwrap().as_slice());
    assert_eq!(INTRINSICS_H, std::fs::read(dir.join("__intrinsics.h")).unwrap().as_slice());
    assert_eq!(HEADERS[0].bytes, META_H);
    assert_eq!(HEADERS[1].bytes, INTRINSICS_H);
    for h in &HEADERS {
        let file = std::fs::read(h.path_in(&repository_resource())).unwrap();
        assert_eq!(h.bytes, file.as_slice(), "{}", h.path);
        assert_eq!(h.digest(), content_digest(&file), "{}", h.path);
    }
    assert_eq!(resource::meta_h_digest(), content_digest(META_H));
    assert_eq!(resource::intrinsics_h_digest(), content_digest(INTRINSICS_H));
    assert_ne!(resource::meta_h_digest(), resource::intrinsics_h_digest());
}

// §8.2: `API_LEVEL` is the value `<slip/meta.h>` gives `__slip_lib_meta`,
// and every feature-test macro of the table is defined with its value.
#[test]
fn s8_2_api_level_is_slip_lib_meta() {
    let text = std::str::from_utf8(META_H).unwrap();
    let value = |name: &str| -> Option<String> {
        text.lines().find_map(|l| {
            let mut words = l.split_whitespace();
            (words.next() == Some("#define") && words.next() == Some(name))
                .then(|| words.next().unwrap_or_default().to_owned())
        })
    };
    assert_eq!(value("__slip_lib_meta"), Some(format!("{API_LEVEL}L")));
    for name in [
        "__slip_lib_meta_calls",
        "__slip_lib_meta_code",
        "__slip_lib_meta_edits",
        "__slip_lib_meta_scope_lookup",
        "__slip_lib_meta_identifier",
    ] {
        assert_eq!(value(name), Some("202611L".to_owned()), "{name}");
    }
}

// ----- the resource directory (§2.1 rule 1) -----------------------------------

// `$SLIP_RESOURCE_DIR` when set and not empty, as given; else the installed
// directory beside the executable when it exists; else the repository's.
#[test]
fn s2_1_resource_dir_order() {
    let s = Scratch::new("dir");
    let exe = s.0.join("bin/slip");
    let named = Path::new("relative/res");
    assert_eq!(resource_dir(&exe, Some(named.as_os_str())), named);
    // Not installed: the repository's `resource/` (a development build).
    let dev = resource_dir(&exe, None);
    assert_eq!(
        std::fs::canonicalize(&dev).unwrap(),
        std::fs::canonicalize(repository_resource()).unwrap()
    );
    assert_eq!(resource_dir(&exe, Some(OsStr::new(""))), dev, "an empty value is not set");
    // Installed.
    std::fs::create_dir_all(s.0.join("bin")).unwrap();
    std::fs::create_dir_all(s.0.join("share/slip/resource")).unwrap();
    assert_eq!(resource_dir(&exe, None), s.0.join("bin/../share/slip/resource"));
    assert_eq!(resource_dir(&exe, Some(named.as_os_str())), named, "the variable comes first");
}

// ----- `write_to` (§2.1 rule 1, `slip resource --write`) ---------------------

// The embedded files land at `include/slip/` under the directory, made if
// absent, replacing what was there, with no temporary file left; what was
// written passes the check.
#[test]
fn s2_1_write_to() {
    let s = Scratch::new("write");
    let dir = s.0.join("a/b");
    write_to(&dir).unwrap();
    std::fs::write(dir.join("include/slip/meta.h"), b"stale").unwrap();
    write_to(&dir).unwrap();
    let mut read = Vec::new();
    for h in &HEADERS {
        let p = h.path_in(&dir);
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(bytes, h.bytes, "{}", h.path);
        read.push((bytes_of(&p), content_digest(&bytes)));
    }
    let mut names: Vec<_> = std::fs::read_dir(dir.join("include/slip"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["__intrinsics.h", "meta.h"]);
    assert_eq!(check_headers(&read, &dir), Ok(()));
}

// An error names the path: a file where a directory must be made.
#[test]
fn s2_1_write_to_error_names_the_path() {
    let s = Scratch::new("write-error");
    std::fs::write(s.0.join("include"), b"a file").unwrap();
    let e = write_to(&s.0).unwrap_err();
    assert!(e.to_string().contains(&s.0.join("include").display().to_string()), "{e}");
}

// ----- test 2: the header check (§2.2, `transform-header`) -------------------

/// What a unit that included `<slip/meta.h>` from `resource` read: the main
/// file, the two headers, a library header.
fn unit_reading(resource: &Path) -> Vec<(Vec<u8>, Digest)> {
    vec![
        (b"/work/transform.cpp".to_vec(), content_digest(b"#include <slip/meta.h>\n")),
        (bytes_of(&HEADERS[0].path_in(resource)), content_digest(META_H)),
        (bytes_of(&HEADERS[1].path_in(resource)), content_digest(INTRINSICS_H)),
        (b"/usr/include/c++/14/string".to_vec(), content_digest(b"// string\n")),
    ]
}

#[test]
fn s2_2_check_accepts_this_builds_headers() {
    let res = Path::new("/opt/slip/share/slip/resource");
    assert_eq!(check_headers(&unit_reading(res), res), Ok(()));
    // Spelled with a trailing separator or a doubled one: the same path.
    let read = unit_reading(Path::new("/opt/slip/share/slip//resource/"));
    assert_eq!(check_headers(&read, res), Ok(()));
    // A relative resource directory, as given.
    let rel = Path::new("share/slip/resource");
    assert_eq!(check_headers(&unit_reading(rel), rel), Ok(()));
}

#[test]
fn s2_2_check_refuses_a_header_not_read() {
    let res = Path::new("/opt/slip/resource");
    for (i, name) in [(1, "slip/meta.h"), (2, "slip/__intrinsics.h")] {
        let mut read = unit_reading(res);
        read.remove(i);
        assert_eq!(check_headers(&read, res), Err(HeaderError::NotRead(name)));
    }
    assert_eq!(check_headers(&[], res), Err(HeaderError::NotRead("slip/meta.h")));
}

#[test]
fn s2_2_check_refuses_a_header_with_one_byte_changed() {
    let res = Path::new("/opt/slip/resource");
    for (i, h) in HEADERS.iter().enumerate() {
        let mut bytes = h.bytes.to_vec();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        let mut read = unit_reading(res);
        read[i + 1].1 = content_digest(&bytes);
        assert_eq!(check_headers(&read, res), Err(HeaderError::Differs(h.name)));
    }
}

// The rule is about `<resource>`: the right bytes read from elsewhere (an
// `-I` of the author's that holds a copy) do not count.
#[test]
fn s2_2_check_refuses_the_right_header_from_another_directory() {
    let res = Path::new("/opt/slip/resource");
    let copy = Path::new("/srv/author/vendored-slip");
    assert_eq!(check_headers(&unit_reading(copy), res), Err(HeaderError::NotRead("slip/meta.h")));
    // One of the two from elsewhere.
    let mut read = unit_reading(res);
    read[2].0 = bytes_of(&HEADERS[1].path_in(copy));
    assert_eq!(check_headers(&read, res), Err(HeaderError::NotRead("slip/__intrinsics.h")));
    // Not resolved: `..` that would lead to the same directory is another path.
    let around = Path::new("/opt/slip/x/../resource");
    assert_eq!(check_headers(&unit_reading(around), res), Err(HeaderError::NotRead("slip/meta.h")));
}

#[test]
fn s12_header_error_names_the_error() {
    assert_eq!(HeaderError::NAME, "transform-header");
    for e in [HeaderError::NotRead("slip/meta.h"), HeaderError::Differs("slip/__intrinsics.h")] {
        assert!(e.to_string().starts_with("transform-header: "), "{e}");
    }
}

// ----- test 3: the headers under another C++26 compiler (§2.1 rule 6) ---------

/// The compilers tried, in order. Each distinct one found on `PATH` that
/// accepts `-std=c++26` is used.
const COMPILERS: &[&str] = &[
    "g++",
    "g++-14",
    "g++-15",
    "g++-16",
    "clang++",
    "clang++-19",
    "clang++-20",
    "clang++-21",
    "clang++-22",
];

/// A candidate selected by executable identity, so a second spelling of the
/// gate's driver still runs through the typed oracle.
enum Compiler {
    Oracle(&'static oracle::Oracle),
    Subject(oracle::Subject),
}

impl Compiler {
    fn find(name: &str) -> Option<Self> {
        if oracle::names_oracle(name) {
            return Some(Self::Oracle(oracle::oracle()));
        }
        oracle::find_subject(&[name]).map(Self::Subject)
    }

    fn path(&self) -> &Path {
        match self {
            Self::Oracle(compiler) => compiler.as_command_word(),
            Self::Subject(compiler) => compiler.path(),
        }
    }

    fn command(&self, tmp: &Path) -> Command {
        let mut command = match self {
            Self::Oracle(compiler) => compiler.compile(),
            Self::Subject(compiler) => {
                let mut command = compiler.command();
                if compiler
                    .path()
                    .file_name()
                    .is_some_and(|n| n.as_encoded_bytes().starts_with(b"clang"))
                {
                    command.args(["--no-default-config", "-fno-crash-diagnostics"]);
                }
                command
            }
        };
        command.env("TMPDIR", tmp);
        command
    }
}

/// The distinct suitable compilers on `PATH`, by the file they resolve to.
fn suitable_compilers(scratch: &Path) -> Vec<(&'static str, Compiler, String)> {
    let probe = scratch.join("probe.cpp");
    let tmp = scratch.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(&probe, "int main() {}\n").unwrap();
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for name in COMPILERS {
        let Some(compiler) = Compiler::find(name) else { continue };
        let real =
            std::fs::canonicalize(compiler.path()).unwrap_or_else(|_| compiler.path().to_owned());
        if seen.contains(&real) {
            continue;
        }
        seen.push(real);
        let mut cmd = compiler.command(&tmp);
        cmd.args(["-std=c++26", "-fsyntax-only"]);
        let accepts = cmd.arg(&probe).output().is_ok_and(|o| o.status.success());
        let version = compiler
            .command(&tmp)
            .arg("--version")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_owned())
            .unwrap_or_default();
        if accepts {
            found.push((*name, compiler, version));
        } else {
            say(&format!("header.rs: {name} ({version}) does not accept -std=c++26; not used"));
        }
    }
    found
}

/// A warning line is allowed only if it is the one about `__call` being used
/// and never defined (GCC: "used but never defined"; Clang:
/// "-Wundefined-inline", "is not defined").
fn is_allowed_warning(line: &str) -> bool {
    line.contains("__call")
        && (line.contains("used but never defined") || line.contains("is not defined"))
}

#[test]
fn s2_1_6_examples_under_another_compiler() {
    let s = Scratch::new("cxx");
    let compilers = suitable_compilers(&s.0);
    assert!(
        !compilers.is_empty(),
        "no C++26 compiler among {COMPILERS:?} on PATH (checked by `cargo xtask ci` preflight)"
    );
    let include = repository_resource().join("include");
    let examples = repository_resource().join("examples");
    let tmp = s.0.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    for (cxx, compiler, version) in &compilers {
        for example in ["swap_arguments.cpp", "rename_function.cpp"] {
            let file = examples.join(example);
            let mut cmd = compiler.command(&tmp);
            cmd.args(["-std=c++26", "-fsyntax-only", "-I"]).arg(&include).arg(&file);
            let out = cmd.output().unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            say(&format!(
                "header.rs: {cxx} ({version}) -std=c++26 -fsyntax-only {example}: {}\n{stderr}",
                out.status
            ));
            assert!(out.status.success(), "{cxx} {example}:\n{stderr}");
            for line in stderr.lines() {
                assert!(!line.contains("error:"), "{cxx} {example}: {line}");
                if line.contains("warning:") {
                    assert!(is_allowed_warning(line), "{cxx} {example}: {line}");
                }
            }
        }
    }
}

/// A transform over `E x` with a `switch` that names every value.
fn every_value(name: &str, values: &[&str], default: bool) -> String {
    let mut out = format!("consteval int all(slip::{name} x) {{\n  switch (x) {{\n");
    for v in values {
        writeln!(out, "    case slip::{name}::{v}: return 1;").unwrap();
    }
    if default {
        out += "    default: return 2;\n";
    }
    out + "  }\n  return 0;\n}\n"
}

/// §6.9: the header's `syntax` and `part` hold the names and the numbers of
/// the host's tables, no other but the reserved one, and are open: a
/// `switch` that names them all and has no `default` is warned about by a
/// compiler that has the warning, one with a `default` is not.
#[test]
fn s6_9_the_enumerations_are_the_hosts_and_open() {
    use slip_script::syntax::{Part, Syntax};
    let syntaxes: Vec<&str> = Syntax::ALL.iter().map(|s| s.name()).collect();
    let parts: Vec<&str> = Part::ALL.iter().map(|p| p.name()).collect();
    let mut equal = String::new();
    for (name, values) in [("syntax", &syntaxes), ("part", &parts)] {
        for (i, v) in values.iter().enumerate() {
            writeln!(equal, "static_assert(static_cast<unsigned>(slip::{name}::{v}) == {i});")
                .unwrap();
        }
        writeln!(
            equal,
            "static_assert(static_cast<unsigned>(slip::{name}::__later) == 0xffffffff);"
        )
        .unwrap();
    }
    common::load(
        "enumerations.cpp",
        &common::with_meta(&(equal + "consteval void transform() {}")),
        &[],
    )
    .expect("the values agree");

    let s = Scratch::new("open");
    let include = repository_resource().join("include");
    let tmp = s.0.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    for (cxx, compiler, version) in &suitable_compilers(&s.0) {
        for (name, values) in [("syntax", &syntaxes), ("part", &parts)] {
            for default in [false, true] {
                let file = s.0.join("open.cpp");
                let body =
                    format!("#include <slip/meta.h>\n{}", every_value(name, values, default));
                std::fs::write(&file, body).unwrap();
                let mut cmd = compiler.command(&tmp);
                cmd.args(["-std=c++26", "-fsyntax-only", "-Wswitch", "-I"]).arg(&include);
                let out = cmd.arg(&file).output().unwrap();
                let stderr = String::from_utf8_lossy(&out.stderr);
                let what = format!("{cxx} ({version}) {name}, default {default}:\n{stderr}");
                assert!(out.status.success(), "{what}");
                let warned: Vec<&str> =
                    stderr.lines().filter(|l| l.contains("[-Wswitch]")).collect();
                assert_eq!(warned.len(), usize::from(!default), "{what}");
                assert!(warned.iter().all(|l| l.contains("__later")), "{what}");
            }
        }
    }
}

/// WP-171 item 6 (`spec/harness.md` §11.5): `Scratch` lives under the crate's
/// work root (`common::work_root()`), not under `std::env::temp_dir()`.
#[test]
fn s11_5_scratch_is_under_work_root() {
    let s = Scratch::new("work-root");
    // test-scratch: one case owner: this test asserts the fixture is under the work root.
    let root = common::work_root();
    assert_eq!(
        s.0.parent(),
        Some(root.as_path()),
        "Scratch directory {} must be under work_root {} (not system temp_dir {})",
        s.0.display(),
        root.display(),
        // test-scratch: never written: the system temp path labels the assertion.
        std::env::temp_dir().display()
    );
}

/// WP-283 fix round 1, N-2: a subject search takes the first file with an
/// execute bit, as the gate's lookup does: a non-executable file of the same
/// name earlier on `PATH` is passed over, and a `PATH` holding only that
/// file finds nothing.
#[test]
fn wp283_oracle_find_on_needs_an_execute_bit() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new("find-on");
    let (first, second) = (s.0.join("first"), s.0.join("second"));
    for (dir, mode) in [(&first, 0o644), (&second, 0o755)] {
        std::fs::create_dir_all(dir).unwrap();
        let f = dir.join("clang++-19");
        std::fs::write(&f, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    let path = std::env::join_paths([&first, &second]).unwrap();
    let subject = oracle::find_subject_on(Some(&path), &["clang++-19"]).unwrap();
    assert_eq!(subject.path(), second.join("clang++-19"));
    let only = std::env::join_paths([&first]).unwrap();
    assert!(oracle::find_subject_on(Some(&only), &["clang++-19"]).is_none());
}

#[test]
#[should_panic(expected = "cannot start LLVM oracle file")]
fn wp283_proc_refuses_the_oracle_by_value() {
    let _ = proc::program(oracle::oracle().as_command_word());
}

#[test]
#[should_panic(expected = "cannot start LLVM oracle file")]
fn wp283_proc_refuses_the_oracle_by_name() {
    let _ = proc::program("clang++-19");
}

#[test]
#[should_panic(expected = "cannot start LLVM oracle file")]
fn wp283_proc_refuses_a_symlink_to_the_oracle() {
    let scratch = Scratch::new("oracle-alias");
    let link = scratch.0.join("another-program");
    std::os::unix::fs::symlink(oracle::oracle().as_command_word(), &link).unwrap();
    let _ = proc::program(&link);
}

#[test]
#[should_panic(expected = "cannot start LLVM oracle file")]
fn wp283_proc_refuses_a_tool_in_the_oracle_installation() {
    let command = oracle::oracle().tool(oracle::LlvmTool::Nm);
    let _ = proc::program(command.get_program());
}

#[test]
#[should_panic(expected = "cannot start LLVM oracle file")]
fn wp283_subject_refuses_the_oracle_by_name() {
    let _ = oracle::find_subject(&["clang++-19"]);
}

#[test]
fn wp283_proc_accepts_non_oracle_programs() {
    assert!(proc::tool("true").status().unwrap().success());
    let scratch = Scratch::new("missing-program");
    let missing = proc::program(scratch.0.join("missing")).output().unwrap_err();
    assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
    let output = oracle::oracle().tool(oracle::LlvmTool::Nm).arg("--version").output().unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn assert_process_shape(command: &Command, args: &[&str], tmp: &Path) {
    assert!(Path::new(command.get_program()).is_absolute(), "{command:?}");
    assert_eq!(
        command.get_envs().collect::<Vec<_>>(),
        [(OsStr::new("TMPDIR"), Some(tmp.as_os_str()))],
        "{command:?}"
    );
    assert_eq!(command.get_args().collect::<Vec<_>>(), args, "{command:?}");
}

fn run_header_child(test: &str) -> Command {
    let mut command = proc::program(std::env::current_exe().unwrap());
    command.env_clear().env("PATH", std::env::var_os("PATH").unwrap_or_default()).args([
        "--exact",
        test,
        "--nocapture",
    ]);
    command
}

fn assert_child_passed(mut command: Command) {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn wp283_oracle_processes_have_their_exact_shape() {
    const CHILD: &str = "SLIP_WP283_HEADER_ENV_CHILD";
    const LINK_ARGS: &[&str] = &["--no-default-config", "-fno-crash-diagnostics", "-fuse-ld=lld"];
    if let Some(root) = std::env::var_os(CHILD) {
        let root = PathBuf::from(root);
        let tmp = root.join("caller-tmp");
        let driver = oracle::oracle();
        let install = root.join("fixture-install");
        let exe = root.join("wp283-print-env");
        let subject_path = std::env::join_paths([&root]).unwrap();
        let subject = oracle::find_subject_on(Some(&subject_path), &["wp283-print-env"]).unwrap();
        assert_eq!(subject.path(), exe);
        let compiler_args = ["--no-default-config", "-fno-crash-diagnostics"];

        let mut expected = b"TMPDIR=".to_vec();
        expected.extend_from_slice(tmp.as_os_str().as_encoded_bytes());
        expected.push(0);
        for (mut command, program, args) in [
            (driver.compile(), install.join("clang++-19"), compiler_args.as_slice()),
            (driver.link(), install.join("clang++-19"), LINK_ARGS),
            (driver.tool(oracle::LlvmTool::Nm), install.join("llvm-nm"), &[]),
            (proc::built(&exe), exe.clone(), &[]),
            (subject.command(), exe, &[]),
        ] {
            assert_eq!(Path::new(command.get_program()), program);
            assert_process_shape(&command, args, &tmp);
            let output = command.output().unwrap();
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stdout, expected, "{command:?}");
        }
        return;
    }

    let scratch = Scratch::new("oracle-shape");
    let source = scratch.0.join("env.cpp");
    std::fs::write(
        &source,
        "extern \"C\" int putchar(int);\n\
         int main(int, char **, char **env) {\n\
           for (; *env; ++env) {\n\
             for (const char *p = *env; *p; ++p) putchar(static_cast<unsigned char>(*p));\n\
             putchar(0);\n\
           }\n\
         }\n",
    )
    .unwrap();
    let exe = scratch.0.join("wp283-print-env");
    let mut link = oracle::oracle().link();
    assert_eq!(link.get_args().collect::<Vec<_>>(), LINK_ARGS);
    let output = link.arg(&source).arg("-o").arg(&exe).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    let install = scratch.0.join("fixture-install");
    std::fs::create_dir(&install).unwrap();
    std::fs::create_dir(scratch.0.join("caller-tmp")).unwrap();
    for name in ["clang++-19", "llvm-nm"] {
        executable::copy_executable(&exe, &install.join(name)).unwrap();
    }
    // Only the child's PATH selects this stand-in. The real oracle linked it
    // above. Each process now prints all of its own environment as NUL words.
    let path = std::env::join_paths([&install]).unwrap();
    let mut child = run_header_child("wp283_oracle_processes_have_their_exact_shape");
    child
        .envs(build_fixture::hostile(scratch.0.path()))
        .env(CHILD, scratch.0.path())
        .env("PATH", path);
    assert_child_passed(child);
}

#[test]
fn wp283_link_oracle_ignores_path_ld() {
    const CHILD: &str = "SLIP_WP283_HEADER_LINK_CHILD";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = PathBuf::from(root);
        assert!(proc::tool("ld").status().unwrap().success(), "the first ld on PATH is silent");
        let output = oracle::oracle()
            .link()
            .arg(root.join("undefined.cpp"))
            .arg("-o")
            .arg(root.join("must-not-link"))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(
            stderr.contains("undefined symbol") && stderr.contains("wp283_missing"),
            "{stderr}"
        );
        assert!(!root.join("must-not-link").exists());
        return;
    }

    let scratch = Scratch::new("oracle-ld");
    let silent = scratch.0.join("silent.cpp");
    std::fs::write(&silent, "int main() {}\n").unwrap();
    let output =
        oracle::oracle().link().arg(&silent).arg("-o").arg(scratch.0.join("ld")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    std::fs::write(
        scratch.0.join("undefined.cpp"),
        "extern int wp283_missing();\nint main() { return wp283_missing(); }\n",
    )
    .unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = std::env::join_paths(
        std::iter::once(scratch.0.path().to_owned()).chain(std::env::split_paths(&path)),
    )
    .unwrap();
    let mut child = run_header_child("wp283_link_oracle_ignores_path_ld");
    child.env(CHILD, scratch.0.path()).env("PATH", path);
    assert_child_passed(child);
}
