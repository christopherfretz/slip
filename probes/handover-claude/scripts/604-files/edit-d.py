# M604D: before the coarse rule, pin the movers whose written declaration holds an error point
p='$BUILD/wt/604e/crates/slip_cli/src/migrate_run/sweep/control.rs'; s=open(p).read()
a='''    let held = pins.is_empty();
'''
assert s.count(a)==1
s=s.replace(a,'''    let mut declared = BTreeSet::new();
    if pins.is_empty() && std::env::var_os("M604D").is_some() {
        let table = basis.fold.physical.as_ref().expect("ladder fold");
        for (id, rejection) in &v.rejected {
            for &(file, at) in &rejection.points {
                let Some(file) = image.overlay.files.get(file) else { continue };
                let before = file.spans.iter().filter(|s| s.post_hi <= at).max_by_key(|s| s.post_hi);
                let pre = before.map_or(at, |s| at - s.post_hi + s.pre_hi);
                let rows = table.declarations.get(&file.path).into_iter().flatten();
                let Some(least) = rows.filter(|w| w.lo <= pre && pre < w.hi).min_by_key(|w| w.hi - w.lo) else {
                    eprintln!("DBG nodecl reader={} row={}:{pre}", show(id), String::from_utf8_lossy(&file.path));
                    continue;
                };
                for key in least.keys.intersection(movers) {
                    eprintln!("DBG cause decl {key} reader={} row={}:{pre}", show(id), String::from_utf8_lossy(&file.path));
                    declared.insert(*key);
                }
            }
        }
    }
    let named = !declared.is_empty();
    let pins = if named { declared } else { pins };
    let held = pins.is_empty();
''')
s=s.replace('''    for (id, rejection) in &v.rejected {
        let mut one''','''    for (id, rejection) in v.rejected.iter().filter(|_| !named) {
        let mut one''')
open(p,'w').write(s)
