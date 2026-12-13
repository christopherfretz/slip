//! Review probe (package 189): an incomplete verify report grants no
//! acceptance (main's rule) unless residue is its only cause. With an
//! independent non-residue failure next to residue, acceptance must stay
//! withheld exactly as in the same report without residue.
use super::*;

fn run_with(residue_on: bool) -> Value {
    let fx = MigrateFixture::new(true);
    let summary_path = fx.stage.join("summary.json");
    let mut summary = read_json(&summary_path);
    let units = get_field(&summary, "units").unwrap().as_array().unwrap();
    let observer = |name: &str| {
        units
            .iter()
            .find_map(|unit| {
                let path = get_field(unit, "main_path")?.as_str()?;
                path.ends_with(name)
                    .then(|| get_field(unit, "observer").unwrap().as_str().unwrap().to_owned())
            })
            .unwrap()
    };
    let pre = observer("clang_rejected_tu.cpp");
    let post = observer("unchanged_tu.cpp");
    let other = observer("verify_rejected_tu.cpp");
    let ids: Vec<_> = units
        .iter()
        .map(|u| get_field(u, "observer").unwrap().as_str().unwrap().to_owned())
        .collect();
    let verify_path = fx.stage.join("verify-report.json");
    let identity = read_json(&verify_path);
    // Without residue the harness verifies only the edited units: keep the
    // fixture's own selection so the report is accepted as consistent.
    let judged: Vec<String> = get_field(&identity, "selected_observers")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let selection: Vec<_> = if residue_on {
        ids.iter().map(String::as_str).collect()
    } else {
        judged.iter().map(String::as_str).collect()
    };
    let other = if selection.contains(&other.as_str()) { other } else { judged[0].clone() };
    if residue_on {
        let site = object(&[
            ("path", Value::Str(fx.layout.src.join("dep/shared.h").display().to_string())),
            ("lo", Value::Int(5)),
            ("hi", Value::Int(12)),
            ("expected_entities", Value::Array(vec![])),
            ("reasons", Value::Array(vec![Value::Str("macro_body".into())])),
            ("observers", Value::Array(vec![Value::Str(pre.clone())])),
        ]);
        *edit_field(&mut summary, "residue") = Value::Array(vec![site]);
        write_json(&summary_path, &summary);
    }
    let residue = |id: &str| {
        object(&[
            ("observer", Value::Str(id.to_owned())),
            ("state", Value::Str("unverifiable".into())),
            ("message", Value::Str("residue".into())),
            ("findings", Value::Int(0)),
            ("indeterminate", Value::Int(0)),
            (
                "independent",
                object(&[
                    ("state", Value::Str("verified".into())),
                    ("message", Value::Str(String::new())),
                ]),
            ),
        ])
    };
    // The independent cause of incompleteness: one observer whose worker
    // evidence is incomplete (the shape of verify_incomplete_exit_...).
    let failed = object(&[
        ("observer", Value::Str(other.clone())),
        ("state", Value::Str("unverifiable".into())),
        ("message", Value::Str("worker evidence incomplete".into())),
        ("findings", Value::Int(0)),
        ("indeterminate", Value::Int(0)),
    ]);
    let failures =
        if residue_on { vec![residue(&pre), residue(&post), failed] } else { vec![failed] };
    let n = selection.len() as i64;
    let verified = n - failures.len() as i64;
    let mut report = verify_report(&selection, n, verified, "incomplete", false, failures);
    copy_verify_report_identity(&identity, &mut report);
    write_json(&verify_path, &report);
    fs::write(fx.stage.join("verify-exit"), "4").unwrap();
    if residue_on {
        replace_judge_record(&fx, "verify", |record| {
            let template = record.jobs[0].clone();
            record.jobs = ids
                .iter()
                .map(|id| Job { observer: Digest::from_hex(id).unwrap(), ..template.clone() })
                .collect();
            record.jobs.sort_by_key(|j| j.observer);
        });
    }
    let mut args = fixture_args(&fx, "1");
    if residue_on {
        args.extend(strs(&["--residue-budget", "1"]));
    }
    let mut out = Vec::new();
    let _ = migrate::run(&fx.repo, &args, &fx.env(), &mut out);
    eprintln!("{}", String::from_utf8_lossy(&out));
    let doc = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    eprintln!("causes (residue={residue_on}): {:?}", get_field(&doc, "causes"));
    get_field(&doc, "totals").unwrap().clone()
}

#[test]
fn zz_incomplete_verify_with_independent_failure_accepts_nobody_with_or_without_residue() {
    let without = run_with(false);
    let with = run_with(true);
    eprintln!("without residue: {without:?}\nwith residue: {with:?}");
    assert_eq!(get_u64(&without, "verified"), Some(0), "main's rule: incomplete accepts none");
    assert_eq!(
        get_u64(&with, "verified"),
        Some(0),
        "an independent failure must still withhold acceptance when residue is present"
    );
}
