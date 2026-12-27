exec(open("$BUILD/562-scratch/sw3.py").read())
ed("migrate.rs",[
('            ensure(units.has(observer), || "it was not selected".to_owned())?;\n            named = true;','            ensure(units.has(observer) || %s, || "it was not selected".to_owned())?;\n            named = true;'%mu("F9-agreement-unit")),
('        4 if has_rejection || run_wide_failure =>','        4 if (has_rejection || run_wide_failure) && !%s =>'%mu("F8-incomplete")),
('    ensure(!reasons.contains(&""),','    ensure(!reasons.contains(&"") || %s,'%mu("F9-reason")),
('            if clean && tiers.by_outcome.contains(observer) =>','            if clean && (tiers.by_outcome.contains(observer) || %s) =>'%mu("F9-by-outcome")),
])
open("$BUILD/562-scratch/names","w").write("\n".join(NAMES)+"\n")
