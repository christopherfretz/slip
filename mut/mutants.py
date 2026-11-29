B='crates/slip_refactor/src/relocate/blocks.rs'
M=[
("N1",B,"matches!(decision.disposition, BlockDisposition::AllMovers | BlockDisposition::Mixed);","matches!(decision.disposition, BlockDisposition::AllMovers);",["slip_refactor:relocate_blocks"]),
("N2",B,"matches!(decision.disposition, BlockDisposition::AllMovers | BlockDisposition::Mixed);","matches!(decision.disposition, BlockDisposition::AllMovers | BlockDisposition::Mixed | BlockDisposition::AllStayers);",["slip_refactor:relocate_blocks"]),
("N3",B,"        if ns_cache.path_with_anon(ast, d) != rule.from {\n            continue;\n        }\n","",["slip_refactor:relocate_blocks"]),
("N4",B,"        self.pins.entry(RawPinSite::Range(file, lo, hi)).or_default().extend(pin_set);\n","        let _ = pin_set;\n",["slip_refactor:relocate_blocks"]),
("N5",B,"if seen_units.insert(k) && !basis.is_stay(&k)? {","if seen_units.insert(k) && { let _ = basis.is_stay(&k)?; true } {",["slip_refactor:relocate_blocks"]),
("N6",'crates/slip_model/src/migrate.rs',"        self.consulted.insert(consult_stay_key(key));\n        Ok(self.stay_part()?.contains(key))","        let r = self.stay_part()?.contains(key);\n        if r { self.consulted.insert(consult_stay_key(key)); }\n        Ok(r)",["slip_refactor:relocate_blocks"]),
("M7",'crates/slip_reduce/src/set.rs',"            if let Some(ps) = &r.pins {\n                let site =\n                    PinSite::Range","            if let Some(ps) = &r.pins && !ps.is_empty() {\n                let site =\n                    PinSite::Range",["slip_reduce:pins","slip_refactor:relocate_blocks"]),
("M8",'crates/slip_reduce/src/records.rs',"(Some(a), Some(b)) => Some(union(&a, b)),","(Some(a), Some(_b)) => Some(a),",["slip_reduce:pins","slip_refactor:relocate_blocks"]),
("M9",'crates/slip_model/src/formats/pins.rs',"if i > 0 && entries[i - 1].site >= entry.site {","if false && i > 0 && entries[i - 1].site >= entry.site {",["slip_model:pins"]),
("M10",B,"if !file_cache.is_owned(def_file) || !sm.load_report(def_file).is_clean() {","if !sm.load_report(def_file).is_clean() {",["slip_refactor:relocate_blocks"]),
("M11",B,"        let needs_rename =\n            matches!(decision.disposition, BlockDisposition::AllMovers | BlockDisposition::Mixed);","        let needs_rename = !mover_keys.is_empty()\n            && matches!(decision.disposition, BlockDisposition::AllMovers | BlockDisposition::Mixed);",["slip_refactor:relocate_blocks"]),
("M12",B,"                DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {\n                    stack.push(member);","                DeclKind::Namespace => continue,\n                DeclKind::LinkageSpec | DeclKind::Export => {\n                    stack.push(member);",["slip_refactor:relocate_blocks"]),
("M13",'crates/slip_reduce/src/pass1.rs',".ok().map(|i| entries[i].pins.clone())",".ok().map(|i| entries[i].pins.clone()).filter(|p| !p.is_empty())",["slip_reduce:pins","slip_refactor:relocate_blocks"]),
("M14",B,"    if let Some((inv_file, inv_lo, inv_hi)) = invocation_range(unit, name_lo) {","    if let Some((f, lo, hi)) = fallback_at {\n        return (f, lo, hi, fallback_macro);\n    }\n    if let Some((inv_file, inv_lo, inv_hi)) = invocation_range(unit, name_lo) {",["slip_refactor:relocate_blocks"]),
]
import sys,json
if sys.argv[1]=="list":
    for m in M: print(m[0], m[1], ",".join(m[4]))
elif sys.argv[1]=="apply":
    for m in M:
        if m[0]==sys.argv[2]:
            s=open(m[1]).read()
            n=s.count(m[2])
            if n!=1: print("BADCOUNT",n); sys.exit(1)
            open(m[1],'w').write(s.replace(m[2],m[3]))
            print("APPLIED",m[0],m[1])
