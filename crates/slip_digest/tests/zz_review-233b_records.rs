//! Re-check b of PR #83 (WP-233 FR1), reviewer probe, not for merge: what P-b's
//! `records` gives for an explicit function specialisation (unit id and its file),
//! TU-local and public, against `Keys::unit_id`.
mod common;

use slip_digest::Input;
use slip_digest::records::records;
use slip_model::keys::RuleTable;

fn probe(tag: &str, a: &str) -> Vec<(String, bool, Option<String>, Option<String>, Option<String>)> {
    let h = "namespace legacy { template <class T> int f(T) { return 0; } }\n";
    let files = [("a.cpp", a), ("h.h", h)];
    let snippet = slip_kiln::snippet::Snippet { files: &files, main: "a.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (out, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> = p
            .sm
            .file_ids()
            .map(|f| match p.path(f) {
                Some(s) if !s.is_empty() && !s.starts_with('<') => format!("/s/{s}").into_bytes(),
                Some(s) => s.as_bytes().to_vec(),
                None => Vec::new(),
            })
            .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            let recs = records(&input, &RuleTable::empty(), slip_digest::ReadOnly::NO_FILE, &[], &[], &[]).expect("records");
            let mut keys = slip_digest::query::Keys::new(&input);
            let mut ids = std::collections::BTreeMap::new();
            for d in ast.decls.ids() {
                if let (Ok(k), Ok(u)) = (keys.key_id(d), keys.unit_id(d)) {
                    ids.insert(k, u);
                }
            }
            recs.iter()
                .filter(|r| r.name.starts_with("legacy::f"))
                .map(|r| {
                    let keys_id = ids.get(&r.id).map(|u| u.to_string()[..16].to_owned());
                    (
                        r.name.clone(),
                        r.tu_local,
                        r.unit_id.map(|u| u.to_string()[..16].to_owned()),
                        r.unit_file.as_ref().map(|f| String::from_utf8_lossy(f).into_owned()),
                        keys_id,
                    )
                })
                .collect::<Vec<_>>()
        });
        (r, p.errors)
    })
    .expect("parses");
    assert_eq!(errors, 0);
    eprintln!("zz233b records {tag}: {out:#?}");
    out
}

#[test]
fn zz_review233b_records_fn_spec() {
    let tl = probe("tu_local", "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 10; }\nint ca() { return legacy::f(X{}); }\n");
    let pb = probe("public", "#include \"h.h\"\nstruct Y {};\ntemplate <> int legacy::f<Y>(Y) { return 10; }\nint ca() { return legacy::f(Y{}); }\n");
    for (n, _, uid, _, kid) in tl.iter().chain(pb.iter()) {
        if let Some(k) = kid {
            assert_eq!(uid.as_ref(), Some(k), "{n}");
        }
    }
    let spec = tl.iter().find(|r| r.0.contains('<')).expect("a record for f<X>");
    assert!(spec.1, "f<X> is TU-local: {spec:?}");
    eprintln!("zz233b tu_local spec unit_file = {:?}", spec.3);
}
