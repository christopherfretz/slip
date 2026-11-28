//! Host-side tests of the written tree (`spec/api.md` §6.9, `docs/wp/WP-181.md`):
//! - `NODE_ENTRY_BYTES <= 16` cost invariant
//! - Laziness: `api.tree_built == 0` for v0 examples (`rename_function.cpp`, `swap_arguments.cpp`)
//! - Header `enum class syntax / part / op` values match `slip_script::tree`
//! - STOP-condition audit: every non-macro written expression has a non-null extent
//! - Source-order invariant on `nodes_of` and `children_of`

use std::path::Path;

use slip_kiln::session::Cancel;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_script::driver::{Budgets, Outcome, with_transform_on_stack};
use slip_script::kiln_subject::{KilnSubject, NODE_ENTRY_BYTES};
use slip_script::resource::META_H;
use slip_script::subject::{Subject, Value};
use slip_script::tree::{Op, Part, Syntax};

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap()
}

/// Cost guide (WP-181): each parent-map entry is at most 16 bytes.
#[test]
fn wp181_node_entry_at_most_16_bytes() {
    assert_eq!(NODE_ENTRY_BYTES, 16);
}

/// Every enumerator in `<slip/meta.h>` for `enum class syntax`, `part` and `op`
/// has the exact discriminant defined in `slip_script::tree`.
#[test]
fn wp181_header_enums_match_rust() {
    let text = std::str::from_utf8(META_H).unwrap();
    let parse_enum = |header: &str| -> Vec<(String, u64)> {
        let start = text.find(header).unwrap_or_else(|| panic!("missing {header}"));
        let body_start = start + text[start..].find('{').unwrap() + 1;
        let body_end = body_start + text[body_start..].find("};").unwrap();
        let mut out = Vec::new();
        for line in text[body_start..body_end].lines() {
            let line = line.split("//").next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let Some((name, val)) = line.split_once('=') else { continue };
            let name = name.trim().to_owned();
            let val: u64 = val.trim().trim_end_matches(',').parse().unwrap();
            out.push((name, val));
        }
        out
    };

    let syntaxes = parse_enum("enum class syntax : unsigned");
    assert_eq!(syntaxes.len(), Syntax::COUNT);
    for (i, (_, v)) in syntaxes.iter().enumerate() {
        assert_eq!(*v, i as u64);
        assert_eq!(Syntax::from_u64(*v).map(|s| s as u64), Some(*v));
    }

    let parts = parse_enum("enum class part : unsigned");
    assert_eq!(parts.len(), Part::COUNT);
    for (i, (_, v)) in parts.iter().enumerate() {
        assert_eq!(*v, i as u64);
        assert_eq!(Part::from_u64(*v).map(|p| p as u64), Some(*v));
    }

    let ops = parse_enum("enum class op : unsigned");
    assert_eq!(ops.len(), Op::COUNT);
    for (i, (_, v)) in ops.iter().enumerate() {
        assert_eq!(*v, i as u64);
        assert_eq!(Op::from_u64(*v).map(|o| o as u64), Some(*v));
    }
}

/// Cost guide & Mutation #5: running the v0 examples (`rename_function.cpp`,
/// `swap_arguments.cpp`) never builds the written tree (`api.tree_built == 0`).
#[test]
fn wp181_v0_examples_keep_tree_built_zero() {
    let resource = repo().join("resource");
    let rename = repo().join("resource/examples/rename_function.cpp");
    let swap = repo().join("resource/examples/swap_arguments.cpp");

    let run_example = |file: &Path, args: &[&str], src: &str| -> u64 {
        let author: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let cancel = Cancel::new();
        let mut built = u64::MAX;
        with_transform_on_stack(&resource, &author, file, 8 << 20, |opened| {
            let mut loaded = opened.expect("compile transform");
            let files = [("main.cpp", src)];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
            parse_with_tables(&snippet, &Extra::default(), |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let owned = |_: &[u8]| true;
                let s = KilnSubject::from_snippet(p, &owned).expect("subject");
                let (outcome, _) = loaded.run(&s, Budgets::default(), &cancel).expect("run");
                let Outcome::Completed(out) = outcome else {
                    panic!("expected completed run, got {outcome:?}");
                };
                let counter = out
                    .counters
                    .iter()
                    .find(|c| c.name == "api.tree_built")
                    .expect("api.tree_built counter present");
                built = counter.value;
                assert_eq!(s.tree_built(), 0, "subject tree must stay unbuilt");
            })
            .unwrap();
        });
        built
    };

    assert_eq!(
        run_example(
            &rename,
            &["-DRENAME_FROM=\"foo\"", "-DRENAME_TO=\"bar\""],
            "int foo(int x) { return x + 1; }\nint y = foo(2);\n",
        ),
        0
    );
    assert_eq!(
        run_example(
            &swap,
            &["-DSWAP_PAIRS={\"foo\",\"bar\"}"],
            "int foo(int a, int b);\nint bar(int a, int b);\nint y = foo(1, 2);\n",
        ),
        0
    );
}

/// STOP-condition audit: checks written expressions across common C++ constructs
/// (non-macro) to verify whether Kiln provides exact extents for every written
/// expression node.
#[test]
fn wp181_non_macro_expression_extents() {
    let src = r"
struct Box {
  int val;
  Box(int x, int y) : val(x + y) {}
  int method(int k) const { return val + k; }
  const Box* self_ptr() const { return this; }
};
int helper(int a, int b);
void all_exprs(int a, int b, bool cond, double d, int* p, int arr[4], Box box) {
  int v1 = helper(a, b);
  int v2 = box.method(1);
  int v3 = box.val;
  Box v4 = Box(a, b);
  int v5 = -a;
  bool v6 = !cond;
  int* v7 = &a;
  int v8 = *p;
  int v9 = a + b;
  a = b;
  a += 1;
  int v10 = cond ? a : b;
  int v11 = static_cast<int>(d);
  int v12 = arr[a];
  int v13 = (a + b);
  int v14[2] = {a, b};
  int* v15 = new int(5);
  delete v15;
  unsigned long v16 = sizeof(a);
  auto v17 = [y = a](int z) { return y + z; };
  if (cond) throw a;
  (void)v1; (void)v2; (void)v3; (void)v4; (void)v5; (void)v6; (void)v7;
  (void)v8; (void)v9; (void)v10; (void)v11; (void)v12; (void)v13;
  (void)v14; (void)v16; (void)v17;
}
";
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let owned = |_: &[u8]| true;
        let s = KilnSubject::from_snippet(p, &owned).expect("subject");
        assert_eq!(s.tree_built(), 0, "not built before tree query");

        let mut null_exprs = Vec::new();
        for &syn in &Syntax::ALL[1..=20] {
            for v in s.nodes_of(syn, None) {
                if let Value::Expression(x) = v
                    && s.extent(v).unwrap().is_none()
                {
                    null_exprs.push((syn, s.display(v), s.no_extent(x)));
                }
            }
        }
        assert_eq!(s.tree_built(), 1, "built after first tree query");
        assert!(
            null_exprs.is_empty(),
            "STOP condition: non-macro written expressions with null extent: {null_exprs:#?}"
        );
    })
    .unwrap();
}
