//! `spec/migrate.md` §9.2. The placement allowlist closes over the database, including commands that
//! never see the edited file.
use super::{Value, fs, get_field, get_str, json, oracle, os, run_slip_env, test_root};

#[test]
fn placement_a5_requires_neutrality_in_every_command() {
    let root = test_root("placement-a5");
    let source = root.join("edit.cpp");
    let other = root.join("other.cpp");
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");
    fs::write(
        &source,
        "#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\n\
         unsigned long long capacity = UINT64_MAX;\n\
         namespace legacy {\nint move() { return 1; }\nnamespace {\n\
         int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
         int main() { return legacy::move() + legacy::stay() + legacy::other() - 6; }\n",
    )
    .unwrap();
    fs::write(&other, "int unrelated();\n").unwrap();
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();

    for (label, closed, requested, only, definition, expected) in [
        ("allowed", true, true, false, "-DUINT64_MAX=99", true),
        ("foreign-definition", true, true, false, "-DUINT64_MAX=namespace", false),
        ("open", false, true, false, "-DUINT64_MAX=99", false),
        ("partial", true, true, true, "-DUINT64_MAX=99", false),
        ("default-off", true, false, false, "-DUINT64_MAX=99", false),
    ] {
        let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
        let commands = [(&source, None), (&other, Some(definition))].map(|(file, extra)| {
            let file = file.to_string_lossy().into_owned();
            let arguments = [compiler.clone(), "-std=c++17".to_owned(), "-c".to_owned()]
                .into_iter()
                .chain(extra.map(str::to_owned))
                .chain([file.clone()])
                .map(Value::Str)
                .collect();
            Value::Object(vec![
                ("directory".into(), Value::Str(root.to_string_lossy().into_owned())),
                ("file".into(), Value::Str(file)),
                ("arguments".into(), Value::Array(arguments)),
            ])
        });
        fs::write(&db, json::write_pretty(&Value::Array(commands.into())).unwrap()).unwrap();

        let store = root.join(format!("{label}-store"));
        let summary = root.join(format!("{label}-summary.json"));
        let patch = root.join(format!("{label}.patch"));
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        for (flag, path) in [
            ("--db", db.as_path()),
            ("--owned", root.as_ref()),
            ("--policy", policy.as_path()),
            ("--store", store.as_path()),
            ("--summary", summary.as_path()),
            ("--patch", patch.as_path()),
        ] {
            args.extend([flag.into(), path.as_os_str().to_owned()]);
        }
        if closed {
            args.push("--closed-world".into());
        }
        if requested {
            args.push("--placement-assumptions".into());
        }
        if only {
            args.extend(os(&["--only", "edit.cpp"]));
        }
        let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
        let report = json::parse(&fs::read(summary).unwrap()).unwrap();
        let a5 = get_field(get_field(&report, "assumptions").unwrap(), "a5").unwrap();
        assert_eq!(get_field(a5, "enabled"), Some(&Value::Bool(closed && requested && !only)));
        let Some(Value::Array(allowed)) = get_field(a5, "allowed") else {
            panic!("{label}: {a5:?}");
        };
        let name = Value::Str("UINT64_MAX".to_owned());
        assert_eq!(allowed.contains(&name), expected, "{label}: {a5:?}");
        if label == "foreign-definition" {
            let Some(Value::Array(refused)) = get_field(a5, "refused") else {
                panic!("{a5:?}");
            };
            assert!(refused.iter().any(|row| get_str(row, "name") == Some("UINT64_MAX")
                && get_str(row, "reason").unwrap().starts_with("non-neutral:")));
        }
        let patch = fs::read_to_string(patch).unwrap_or_default();
        assert_eq!(patch.contains("acme::move()"), expected, "{label}: {patch}");
        // The anonymous run requires a second certificate from RequalSession.
        assert_eq!(patch.contains("namespace legacy { namespace {"), expected, "{label}: {patch}");
    }
}
