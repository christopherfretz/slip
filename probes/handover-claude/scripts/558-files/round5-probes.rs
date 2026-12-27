
#[test]
fn zzprobe_rounds() {
    for (name, header, other) in [("bare", HEADER.to_string(), None), ("two", HEADER.to_string(), Some(BEFORE)), ("late", with_later_directive(), None), ("late2", with_later_directive(), Some(BEFORE)), ("file", FILE_SCOPE.to_string(), None), ("file2", FILE_SCOPE.to_string(), Some(BEFORE))] {
        for rounds in ["8", "9", "10", "11"] {
            let root = test_root(&format!("wp558-zz-{name}-{rounds}"));
            let mut files = vec![("bits.h", BITS), ("shared.h", &*header), ("dep/old.h", OLD)];
            if let Some(b) = other { files.push(("b.cpp", b)); }
            let s = run_with_options(&root, rounds, if name == "late" { INCLUDE } else { AFTER }, "", &files, &["--judged-control"]);
            let c = report(&s).get("judged_control").unwrap();
            println!("ZZ {name} {rounds} {:?} stop={:?} fwd={:?} j={:?} skips={:?} wt={:?} units={:?}", get_str(&s, "stop_reason"), get_str(c, "stop"), get_str(c, "forward_stop"), get_u64(c, "judgments"), c.get("directive_skips"), c.get("withdrawal_trial"), rows(c, "units").iter().map(|u| get_str(u, "state")).collect::<Vec<_>>());
        }
    }
}

#[test]
fn zzfix() {
    let root = test_root("wp558-zzfix");
    let files = [("bits.h", BITS), ("shared.h", HEADER), ("dep/old.h", OLD)];
    let s = run_with_options(&root, "9", AFTER, "", &files, &["--judged-control"]);
    let c = report(&s).get("judged_control").unwrap();
    println!("ZZ fix {:?} skips={:?}", get_str(c, "forward_stop"), c.get("directive_skips"));
}
