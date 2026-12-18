//! Review probes for the refusal-chain census (`spec/harness.md` §6.6). The
//! helpers are copied from `requal_chains.rs`; `zz_`: not permanent tests.
#![allow(dead_code)]
use super::*;
use std::collections::BTreeMap;

/// One `slip migrate run` (`legacy` to `acme`, `dep/` read-only) with the census
/// on or off; both runs of a case read the same sources.
struct CensusRun {
    out: PathBuf,
    summary: Value,
}

/// A case's two runs, census on and off, with the root that holds them.
struct Inert {
    _root: case_scratch::Scratch,
    on: CensusRun,
}

impl CensusRun {
    fn store(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.out.join("store").join(name)).ok()
    }

    fn rounds(&self) -> usize {
        rounds_of(&self.summary).len()
    }

    /// Round `r`'s `requal-chains.<r>` lines, split into columns.
    fn chains(&self, r: usize) -> Vec<Vec<String>> {
        let text = self.store(&format!("requal-chains.{r}")).unwrap_or_default();
        text.lines().map(|l| l.split('\t').map(str::to_owned).collect()).collect()
    }
}

/// A case's sources under a fresh root: `src/` with `files` and the compile
/// database of `tus`.
fn census_case(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> case_scratch::Scratch {
    let root = test_root(&format!("requal-chains-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    write_cdb(&src, oracle::oracle().as_command_word(), tus);
    root
}

fn census_run(root: &Path, census: bool) -> CensusRun {
    let src = root.join("src");
    let out = root.join(if census { "on" } else { "off" });
    fs::create_dir(&out).unwrap();
    let mut cmd = proc::program(slip_bin());
    cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &src.join("compile_commands.json")),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--policy", &root.join("policy")),
        ("--store", &out.join("store")),
        ("--summary", &out.join("summary.json")),
        ("--patch", &out.join("final.patch")),
        ("--vfs", &out.join("vfs.json")),
        ("--declared", &out.join("declared.decl")),
        ("--relative-to", &src),
    ] {
        cmd.arg(flag).arg(path);
    }
    cmd.env("SLIP_HARNESS", "1");
    if census {
        cmd.env("SLIP_REQUAL_CENSUS", "1");
    } else {
        cmd.env_remove("SLIP_REQUAL_CENSUS");
    }
    let done = cmd.output().unwrap();
    assert!(
        done.status.success(),
        "{}: {}\n{}",
        out.display(),
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    let summary = json::parse(&fs::read(out.join("summary.json")).unwrap()).unwrap();
    CensusRun { out, summary }
}

/// `v` without what a run measures (wall time, memory) or where it wrote.
fn decided(v: &Value, on: &Path, off: &Path) -> Value {
    match v {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(k, _)| {
                    !(k.contains("wall")
                        || k.contains("rss")
                        || k.ends_with("_ns")
                        || k == "phases")
                })
                .map(|(k, v)| (k.clone(), decided(v, on, off)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(|v| decided(v, on, off)).collect()),
        Value::Str(s) => Value::Str(
            s.replace(&*on.to_string_lossy(), "<out>").replace(&*off.to_string_lossy(), "<out>"),
        ),
        v => v.clone(),
    }
}

/// The census on and off decide the same: the summary (less what the run
/// measures), each round's basis, pin and stay explanations, and the patch are
/// byte-identical; only the census run writes `requal-chains.<round>`.
fn assert_census_inert(tag: &str, files: &[(&str, &str)], tus: &[&str], policy: &str) -> Inert {
    let root = census_case(tag, files, tus);
    fs::write(root.join("policy"), policy).unwrap();
    let off = census_run(&root, false);
    let on = census_run(&root, true);
    assert_eq!(
        decided(&on.summary, &on.out, &off.out),
        decided(&off.summary, &on.out, &off.out),
        "{tag}: summaries differ"
    );
    assert_eq!(on.rounds(), off.rounds(), "{tag}");
    for r in 1..=on.rounds() {
        for name in ["pins-explain", "stay-explain"] {
            let name = format!("{name}.{r}");
            assert_eq!(on.store(&name), off.store(&name), "{tag}: {name}");
        }
        let basis = format!("basis.{r}");
        assert_eq!(
            fs::read(on.out.join("store").join(&basis)).ok(),
            fs::read(off.out.join("store").join(&basis)).ok(),
            "{tag}: {basis}"
        );
        assert!(off.store(&format!("requal-chains.{r}")).is_none(), "{tag}: round {r}");
        assert!(on.store(&format!("requal-chains.{r}")).is_some(), "{tag}: round {r}");
    }
    assert_eq!(
        fs::read_to_string(on.out.join("final.patch")).ok(),
        fs::read_to_string(off.out.join("final.patch")).ok(),
        "{tag}: patch"
    );
    Inert { _root: root, on }
}

/// The columns of the chain at `file` `lo` in `chains`.
fn chain_at<'a>(chains: &'a [Vec<String>], file: &str, lo: u64) -> &'a [String] {
    let found: Vec<&Vec<String>> = chains
        .iter()
        .filter(|c| c[1].ends_with(&format!("/{file}")) && c[2] == lo.to_string())
        .collect();
    assert_eq!(found.len(), 1, "{file}@{lo}: {chains:#?}");
    found[0]
}

/// A chain's links as `step=outcome`, in order.
fn links(chain: &[String]) -> Vec<String> {
    chain[9..]
        .iter()
        .map(|col| {
            let f: BTreeMap<&str, &str> =
                col.split(';').filter_map(|x| x.split_once('=')).collect();
            assert!(f.contains_key("record"), "{col}");
            format!("{}={}", f["step"], f["outcome"])
        })
        .collect()
}

/// Round `r`'s `site` lines of `pins-explain.<r>`: (file, lo, hi) to the
/// number of keys the site pins.
fn site_pins(run: &CensusRun, r: usize) -> BTreeMap<(String, String, String), String> {
    let text = run.store(&format!("pins-explain.{r}")).unwrap();
    text.lines()
        .filter(|l| l.starts_with("site\t"))
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            ((c[3].to_owned(), c[4].to_owned(), c[5].to_owned()), c[7].to_owned())
        })
        .collect()
}

/// The offset of `needle` in `text`.
fn offset(text: &str, needle: &str) -> u64 {
    text.find(needle).unwrap_or_else(|| panic!("{needle}")) as u64
}

/// Every chain of every round, as `round file@lo: links`.
fn dump(case: &Inert) -> Vec<String> {
    let mut out = Vec::new();
    for r in 1..=case.on.rounds() {
        for c in case.on.chains(r) {
            let file = c[1].rsplit('/').next().unwrap_or("").to_owned();
            out.push(format!("r{r} {file}@{}: {}", c[2], links(&c).join(" > ")));
        }
    }
    eprintln!("CHAINS {out:#?}");
    out
}

/// A plain root the fold refuses at its block (an opaque `#embed` reading of
/// the header: `include_split`; its stayer then uncovered: `stay_not_honoured`)
/// with no member refusal: the basis holds no root movers row for it, so
/// `plan_root_wraps` errs and the census must record `wrap=blocked_by:block`.
/// This reaches `census_after_block`'s `Err` arm, which no PR test reaches:
/// with that arm set to `admitted` the chain reads `wrap=admitted` and this
/// test fails (the PR's named survivor).
#[test]
fn zz_census_fold_refused_root_without_member_refusal_is_blocked_by_block() {
    let h =
        "#pragma once\nnamespace legacy {\nint moves() { return 1; }\nint s() { return 2; }\n}\n";
    let files = [
        ("a.h", h),
        ("a.cpp", "#include \"a.h\"\nint main() { return legacy::moves() + legacy::s(); }\n"),
        (
            "e.cpp",
            "const unsigned char data[] = {\n#embed \"a.h\"\n};\nint main() { return data[0]; }\n",
        ),
    ];
    let case = assert_census_inert("zz-embed-p", &files, &["a.cpp", "e.cpp"], "stay legacy::s()\n");
    dump(&case);
    let round1 = case.on.chains(1);
    assert_eq!(
        links(chain_at(&round1, "a.h", offset(h, "namespace legacy"))),
        [
            "block=refused:include_split",
            "block=refused:stay_not_honoured",
            "located=admitted",
            "wrap=blocked_by:block"
        ]
    );
}

/// A Slip-side block refusal (`inline_mismatch`: an inline root reopened by a
/// macro-written opening not written `inline`) leaves the basis's macro cut in
/// place, so the census walks on to the wrap and blocks the root cut on it.
#[test]
fn zz_census_slip_block_refusal_walks_on_to_the_wrap() {
    let src = "namespace acme {}\ninline namespace legacy { int a() { return 0; } }\n#define OPEN namespace legacy {\nOPEN\nint moves() { return 1; }\n}\n";
    let case = assert_census_inert("zz-inline", &[("a.cpp", src)], &["a.cpp"], "");
    dump(&case);
    let round1 = case.on.chains(1);
    assert_eq!(
        links(chain_at(&round1, "a.cpp", offset(src, "OPEN\nint"))),
        [
            "block=refused:inline_mismatch",
            "wrap=refused:macro_body:not_plain:inline",
            "root_cut=blocked_by:wrap"
        ]
    );
}
