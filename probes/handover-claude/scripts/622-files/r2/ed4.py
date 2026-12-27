import re
p='$BUILD/wt/622/crates/slip_cli/tests/migrate_run/'
def ed(f,rs):
    s=open(p+f).read()
    for a,b in rs:
        assert s.count(a)==1,(f,s.count(a),a); s=s.replace(a,b)
    open(p+f,'w').write(s)
ed('wp622_programs.rs',[
('''control first. What a mode publishes gives the values of the sources with
//! Clang and with GCC; `wp622_programs/*.txt` says which modes publish.
''','''control first. What a mode publishes gives the values of the sources with
//! Clang and with GCC; `wp622_programs/*.txt` says which modes publish. Site
//! ladders and ordinary mode are run where they answer otherwise than the
//! judged control, and for the known wrong programs.
'''),
('''            let error = case.fold_error.contains(&mode);
''','''            let answer = |mode| (case.publishes.contains(&mode), case.fold_error.contains(&mode));
            if mode != "judged" && answer(mode) == answer("judged") && case.wrong.is_none() {
                continue;
            }
            let error = case.fold_error.contains(&mode);
'''),
])
s=open(p+'wp622_c_linkage.rs').read()
a=s.index("/// GCC 13 and GCC 14, those that are on PATH"); b=s.index("/// What GCC's programs of `sources`")
s=s[:a]+'''/// GCC 13, else GCC 14, and its version. The values below were taken with
/// both, so another version is no substitute.
fn gcc_tool() -> Option<&'static (oracle::Subject, String)> {
    static TOOL: std::sync::OnceLock<Option<(oracle::Subject, String)>> =
        std::sync::OnceLock::new();
    let version = |gcc: &oracle::Subject| {
        let out = gcc.command().arg("-dumpfullversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    TOOL.get_or_init(|| {
        let found = |major: &str| {
            [format!("g++-{major}"), "g++".to_owned()].iter().find_map(|name| {
                let gcc = oracle::find_subject(&[name])?;
                let version = version(&gcc);
                version.starts_with(&format!("{major}.")).then_some((gcc, version))
            })
        };
        found("13").or_else(|| found("14"))
    })
    .as_ref()
}

'''+s[b:]
for a,b in [
('''    let tools = gcc_tools();
    if tools.is_empty() {
''','''    let Some((gcc, version)) = gcc_tool() else {
'''),
('''        eprintln!("SKIP {tag}, GCC half: neither GCC 13 nor GCC 14 on PATH");
        return None;
    }
''','''        eprintln!("SKIP {tag}, GCC half: neither GCC 13 nor GCC 14 on PATH");
        return None;
    };
    eprintln!("{tag}: GCC {version}, -O2");
'''),
('''    let returned = |(gcc, version): &(oracle::Subject, String), image: &str| {
        eprintln!("{tag} {image}: GCC {version}, -O2");
''','''    let returned = |image: &str| {
'''),
('''            eprintln!("{}", String::from_utf8_lossy(&out.stderr));
            return None;''','''            eprintln!("{tag} {image}: {}", String::from_utf8_lossy(&out.stderr));
            return None;'''),
('''    let all = |image: &str| {
        let values: Vec<_> = tools.iter().map(|tool| returned(tool, image)).collect();
        assert!(values.iter().all(|v| *v == values[0]), "{tag} {image}: {values:?}");
        values[0]
    };
    let before = all("sources");
''','''    let before = returned("sources");
'''),
('Some([before, all("image")])','Some([before, returned("image")])'),
]:
    assert s.count(a)==1,a; s=s.replace(a,b)
open(p+'wp622_c_linkage.rs','w').write(s)
