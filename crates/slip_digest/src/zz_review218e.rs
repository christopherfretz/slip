//! WP-218 re-check e probes (not for landing).

fn run(src: &str) -> String {
    let snippet = slip_kiln::snippet::Snippet { files: &[("main.cpp", src)], main: "main.cpp", include: &[""], std: "c++20" };
    slip_kiln::snippet::parse(&snippet, |p| {
        let first = p.diagnostics.lines().filter(|l| l.contains("error") || l.contains("warning")).take(2).collect::<Vec<_>>().join(" | ");
        format!("errors={} warnings={} {first}", p.errors, p.warnings)
    })
    .expect("parses")
}

#[test]
fn zz_review218e_abi_tagless() {
    let body = include_str!("zz_review218e_abi.cpp");
    let mut rows = Vec::new();
    for v in 1..=20 {
        rows.push(format!("A{v} {}", run(&format!("#define V {v}\n{body}"))));
    }
    eprintln!("ROWS\n{}", rows.join("\n"));
}
