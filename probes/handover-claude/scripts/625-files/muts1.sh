S=$BUILD/625-scratch
O=crates/slip_refactor/src/relocate/survey_owned_refs.rs; R=crates/slip_refactor/src/relocate/mod.rs
A='        units.retain(|key| written.contains(key) || !reader.dependencies.contains(key));'
MF="wp625_a_frozen wp625_a_unit wp625_a_header"
export MF
bash $S/mut.sh nofilter $O "$A" '        let _ = written;'
bash $S/mut.sh nowritten $O "$A" '        let _ = written; units.retain(|key| !reader.dependencies.contains(key));'
bash $S/mut.sh writtenonly $O "$A" '        units.retain(|key| written.contains(key));'
bash $S/mut.sh depall $O 'if !self.keys.owned(unit) {' 'if self.keys.owned(unit) {'
B='            if !ns_cache.under_from(ast, friend_ent) {'
MF="wp625_a_class wp625_a_friend wp625_a_held"
bash $S/mut.sh tieall $R "$B" '            if false {'
bash $S/mut.sh tienone $R "$B" '            if true {'
echo done > $S/muts1.done
