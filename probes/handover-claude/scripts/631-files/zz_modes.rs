use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::tree::Tree;
use slip_kiln::{ParseOptions, Unit};
fn nm(ast: &Ast, d: DeclId) -> String {
    let n = ast.decls.get(d);
    format!("{:?}:{}", n.kind(), n.name().as_ident().map_or("-".into(), |s| s.as_str(ast.symbols()).to_string()))
}
fn lists(u: &Unit<'_>) -> (Vec<String>, Vec<String>) {
    let a = u.ast();
    (
        a.templates.ref_var_insts().iter().map(|&(x, after, v)| format!("{} @{} {after}", nm(a, v), nm(a, x))).collect(),
        a.templates.end_of_tu_defs().iter().map(|&d| nm(a, d)).collect(),
    )
}
const T: &str = "inline int n; inline int next() { return ++n; }\n\
 template<class T> struct X { static int mx; static const int cx; }; template<class T> int X<T>::mx = next(); template<class T> const int X<T>::cx = next();\n\
 template<class T> int vt = next(); template<class T> const int ct = next(); template<class T> int fn() { return X<T>::cx + vt<T>; }\n";
const M: &str = "int a = next(); int* u1 = &X<int>::mx; int arr = X<long>::cx; int b = next(); int* u3 = &vt<char>; int c = ct<int>; int d = fn<short>(); static_assert(sizeof(X<int[2]>::cx) == 4); static_assert(sizeof(ct<short>) == 4 && noexcept(ct<long>)); int e = next();\n";
#[test]
fn zz() {
    let exe = std::env::current_exe().unwrap();
    for std in ["c++17", "c++20", "c++23"] {
        let main = format!("#include \"t.h\"\n{M}");
        let imp = format!("import m;\n{M}");
        let ex = "export module m;\nexport inline int n; export inline int next() { return ++n; }\n\
 export template<class T> struct X { static int mx; static const int cx; }; template<class T> int X<T>::mx = next(); template<class T> const int X<T>::cx = next();\n\
 export template<class T> int vt = next(); export template<class T> inline const int ct = next(); export template<class T> int fn() { return X<T>::cx + vt<T>; }\n\
 int in_mod = X<unsigned>::cx; int* in2 = &X<unsigned>::mx;\n".to_owned();
        let t = Tree::new(exe.parent().unwrap(), "zz", &[("t.h", T.as_bytes()), ("main.cpp", main.as_bytes()), ("imp.cpp", imp.as_bytes()), ("m.cppm", ex.as_bytes())]).unwrap();
        let root = t.root().to_string_lossy().into_owned();
        for tables in [false, true] {
        for (f, args) in [("main.cpp", vec![]), ("imp.cpp", vec!["-fkiln-bmi-image".to_owned(), format!("-fmodule-file=m={root}/m.pcm")]), ("m.cppm", vec![])] {
            if std == "c++17" && f != "main.cpp" { continue; }
            if f == "imp.cpp" {
                let r = loud(&[&format!("-std={std}"), "-fkiln-bmi-image", "-fkiln-reproducible-time", "--precompile", &format!("{root}/m.cppm"), "-o", &format!("{root}/m.pcm")]);
                println!("precompile {r:?}");
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let obs = t.observer(f, std, &args);
            let mut o = ParseOptions::default(); o.written = tables; o.pp_record = tables; o.discard_marks = tables;
            let (shard, r) = match t.parse(&obs, &o, |u| (lists(u), u.verify_snapshot())) { Ok(x) => x, Err(e) => { println!("## {std} {f} ERR {e}"); continue } };
            let Some((l, snap)) = r else { println!("## {std} {f} tables {tables} NO UNIT"); continue };
            println!("## {std} {f} tables {tables}\n  ref {:#?}\n  end {:?}", l.0, l.1);
            match snap {
                None => println!("  snapshot none"),
                Some(b) => {
                    let l2 = slip_kiln::with_verify_snapshot(&obs, shard.inputs.as_deref().unwrap(), &b, |u| lists(u));
                    println!("  snapshot restored {} same {}", l2.is_some(), l2.as_ref() == Some(&l));
                }
            }
        }}
    }
}

fn loud(a: &[&str]) -> i32 {
    let a: Vec<String> = a.iter().map(|s| (*s).to_owned()).collect();
    kiln_driver::run_as("kiln++", &a, kiln_driver::Io { stdout: Box::new(std::io::sink()), stderr: kiln_driver::SharedWriter::new(std::io::stderr()), stdin: Box::new(std::io::empty()) })
}
