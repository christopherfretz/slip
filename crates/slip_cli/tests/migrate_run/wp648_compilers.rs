//! WP-648. Where the compilers give one program two values, the edit can
//! change GCC's alone. Slip judges by the front end, which reads as Clang.
use super::oracle::image::{GCCS, differs};
use super::*;

const MODES: [&[&str]; 2] = [&["--site-ladders"], &[]];

/// A value, before the move and after it.
struct Moved {
    name: &'static str,
    member: &'static str,
    /// Line 5 of the program. The call begins there.
    caller: &'static str,
    clang: [i32; 2],
    /// What the lane says of both GCCs, where they return another value.
    gcc: Option<[&'static str; 2]>,
}

/// A STATED LIMIT, not wanted behaviour (WP-656). The run refuses nothing and
/// publishes an image that is right with Clang and has another value with
/// GCC. For `source_location::current()` as a default argument, Clang gives
/// the column where the call begins and GCC that of the call's `(`, which
/// moves with the length of the qualifier. `line()` does not move.
#[test]
fn wp648_limit_a_default_location_has_another_column_with_gcc() {
    let programs = [
        Moved {
            name: "template",
            member: "column",
            caller: "template <class T> int f(T) { int a[llvm::here(T())]; return sizeof(a) / 4; }",
            clang: [37, 37],
            gcc: Some([
                "exit status: 47, \"\"; Clang's: exit status: 37,",
                "exit status: 48, \"\"; Clang's: exit status: 37,",
            ]),
        },
        Moved {
            name: "no-template",
            member: "column",
            caller: "int f(int) { int a[llvm::here(1)]; return sizeof(a) / 4; }",
            clang: [20, 20],
            gcc: Some([
                "exit status: 30, \"\"; Clang's: exit status: 20,",
                "exit status: 31, \"\"; Clang's: exit status: 20,",
            ]),
        },
        Moved {
            name: "run-time",
            member: "column",
            caller: "int f(int v) { return llvm::here(v); }",
            clang: [23, 23],
            gcc: Some([
                "exit status: 33, \"\"; Clang's: exit status: 23,",
                "exit status: 34, \"\"; Clang's: exit status: 23,",
            ]),
        },
        Moved {
            name: "line",
            member: "line",
            caller: "int f(int) { int a[llvm::here(1)]; return sizeof(a) / 4; }",
            clang: [5, 5],
            gcc: None,
        },
    ];
    for Moved { name, member, caller, clang, gcc } in programs {
        let main = format!(
            "#include <source_location>
namespace llvm {{
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) {{ return l.{member}(); }}
}}
{caller}
int main() {{ return f(1); }}
"
        );
        for standard in ["c++20", "c++23"] {
            let mut published = None;
            for mode in MODES {
                let tag = format!("wp648-{name}-{standard}{}", mode.concat());
                let root = test_root(&tag);
                let options = [&["--from", "llvm", "--to", "mason"], mode].concat();
                let summary =
                    wp438_judge::run_with_standard(&root, "10", &main, "", &[], &options, standard);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                let line = format!("\n+{}\n", caller.replace("llvm", "mason"));
                assert!(patch.contains(&line), "{tag}: {patch}");
                // Every mode publishes the same image. It is judged once.
                let (first, ..) = published.get_or_insert_with(|| (patch.clone(), root));
                assert_eq!(patch, *first, "{tag}");
            }
            let (_, root) = published.unwrap();
            let values =
                [None, Some(root.join("vfs.json"))].into_iter().enumerate().map(|(i, vfs)| {
                    let _column = gcc.map(|says| differs(&GCCS, says[i]));
                    let mut link = oracle::oracle().link();
                    link.arg(format!("-std={standard}")).arg(root.join("src/m.cpp"));
                    if let Some(vfs) = vfs {
                        link.arg("-ivfsoverlay").arg(vfs);
                    }
                    let out = link.arg("-o").arg(root.join("prog")).output().unwrap();
                    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                    proc::built(&root.join("prog")).status().unwrap().code().unwrap()
                });
            assert_eq!(values.collect::<Vec<_>>(), clang, "{name} {standard}");
        }
    }
}
