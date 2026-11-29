    if let Some(path) = std::env::var_os("ZZ208_DUMP") {
        use std::hash::{Hash as _, Hasher as _};
        use std::io::Write as _;
        let h = |s: String| {
            let mut x = std::collections::hash_map::DefaultHasher::new();
            s.hash(&mut x);
            x.finish()
        };
        let strict = h(format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
            output.digests, output.causes, output.names, output.rule_use, output.kept,
            output.name_strings, output.namespace_parts
        ));
        let all = h(format!("{output:?}"));
        let mut first: Vec<&str> = output.names.iter().map(|(_, n)| n.as_str()).collect();
        first.sort_unstable();
        first.truncate(4);
        let deep = output.causes.iter().filter(|(_, c)| format!("{c:?}").contains("walk/depth")).count();
        let line = format!(
            "{strict:016x} {all:016x} deep={deep} n={} {:?}\n",
            output.names.len(),
            first.iter().map(|s| &s[..s.len().min(40)]).collect::<Vec<_>>()
        );
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }
