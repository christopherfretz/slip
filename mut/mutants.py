# (id, group, file, old, new)
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c/"
OL = "crates/slip_digest/src/owned_lists.rs"
KEYS = "crates/slip_digest/src/keys.rs"
OWN = "crates/slip_digest/src/owned.rs"
WALK = "crates/slip_digest/src/walk.rs"
MAP = "crates/slip_digest/src/map.rs"
FMT = "crates/slip_model/src/formats/owned_lists.rs"
M = [
 ("R4", "D", OL, "                if kind == KeyKind::Namespace {\n                    continue;\n                }\n", ""),
 ("R5", "D", OL, "            chain.reverse();\n            let mut first_in_file", "            let mut first_in_file"),
 ("R6", "D", OL, "w.located(w.representative(e))", "w.located(e)"),
 ("R7", "D", OL, "                if w.candidate_namespace(e).is_some() && w.owned(e) {\n                    unkeyed += 1;\n                }", "                if w.candidate_namespace(e).is_some() && w.owned(e) {\n                }"),
 ("H7", "D", WALK, "    let names = if options.names {", "    let zz_ol = if options.owned_lists { crate::owned_lists::lists(&mut w) } else { (Vec::new(), 0) };\n    let names = if options.names {"),
 ("FR1-M1", "M", FMT, "        if sp.space.disc.is_some() {\n            return Some((ListLoc::SpaceDisc(i), \"space key has a discriminator\"));\n        }\n", ""),
 ("FR1-S1", "M", FMT, "if !matches!(sp.space.name, Name::Identifier(_) | Name::Anonymous) {", "if sp.space.name.validate().is_err() {"),
 ("FR1-Add", "D", KEYS, "        if self.all_instantiated(e) {\n            return None;\n        }\n        Some(ns)", "        Some(ns)"),
 ("FR1-N4", "D", MAP, "let ro = ReadOnlyFiles::new(Some(ownership), input.sm, &classify_path);", "let _ = &classify_path; let ro = ReadOnlyFiles::new(Some(ownership), input.sm, input.subject_path);"),
 ("FR1-M12", "D", WALK, "    crate::units::collect(&mut w);\n", "    crate::units::collect(&mut w);\n    let _zz = if options.owned_lists { crate::owned_lists::lists(&mut w) } else { (Vec::new(), 0) };\n"),
 ("Q1-any", "D", KEYS, "!chain.is_empty() && chain.iter().all(|&d| crate::templ::made_by_instantiation(self, d))", "chain.iter().any(|&d| crate::templ::made_by_instantiation(self, d))"),
 ("Q2-exist-nocheck", "D", OWN, "        } else if self.candidate_namespace(e).is_none() {\n            (false, n_cause)\n", ""),
 ("Q3-exist-before-listed", "D", OWN, "        let (n_listed, n_cause) = self.listed_res(n);\n        let (ans, cause) = if n_listed {", "        let zz_cand = self.candidate_namespace(e).is_none();\n        let (n_listed, n_cause) = if zz_cand { (false, None) } else { self.listed_res(n) };\n        let (ans, cause) = if n_listed {"),
 ("Q4-unkeyed-keyns", "D", OL, "                if w.candidate_namespace(e).is_some() && w.owned(e) {", "                if w.key_namespace(e).is_some() && w.owned(e) {"),
 ("Q5-rep-only", "D", KEYS, "!chain.is_empty() && chain.iter().all(|&d| crate::templ::made_by_instantiation(self, d))", "{ let _ = &chain; crate::templ::made_by_instantiation(self, self.representative(e)) }"),
 ("Q6-S5-before-ownlists", "D", WALK, "    let (made, fixed) = crate::own_lists::lists(&mut w, counting.as_ref());", "    let zz_ol = if options.owned_lists { crate::owned_lists::lists(&mut w) } else { (Vec::new(), 0) };\n    let (made, fixed) = crate::own_lists::lists(&mut w, counting.as_ref());"),
 ("Q7-empty-chain", "D", KEYS, "!chain.is_empty() && chain.iter().all(", "chain.iter().all("),
 ("Q8-exist-true", "D", OWN, "        } else if self.candidate_namespace(e).is_none() {\n            (false, n_cause)\n", "        } else if self.candidate_namespace(e).is_none() {\n            (true, None)\n"),
]
