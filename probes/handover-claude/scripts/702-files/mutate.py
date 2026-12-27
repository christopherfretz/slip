# throwaway: env-gated mutants (SLIP_MUT). Undo with git checkout of the listed files.
import os
os.chdir('$BUILD/wt/702/crates')
M='std::env::var("SLIP_MUT").is_ok_and(|m| m == "%s")'
def sub(p,*prs):
    s=open(p).read()
    for a,b in prs:
        assert s.count(a)==1,(p,a[:70],s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
C='slip_cli/src/migrate_run/sweep/control/'
# noverdict: an image with a stay is taken without the judge. ign-<reason>: rejections for that reason alone are not one.
sub(C+'compare.rs',('''        #[cfg(test)]
        self.fault(only.is_some(), &mut readers);
''','''        let mutant = std::env::var("SLIP_MUT").unwrap_or_default();
        let mut freed = false;
        for (id, r) in &mut readers {
            let why = rows.all.iter().filter(|((o, _), _)| o == id).map(|(_, (why, _))| *why);
            let ignored = mutant.strip_prefix("ign-").is_some_and(|m| why.clone().all(|w| w == m));
            if !r.accepted && (ignored || mutant == "noverdict" && !self.p.trace.stays.is_empty()) {
                freed = true;
                r.accepted = true;
                r.rows.clear();
                r.untargeted.clear();
            }
        }
        #[cfg(test)]
        self.fault(only.is_some(), &mut readers);
'''),
('let publishes = only.is_none() && judged.publishes();','let publishes = only.is_none()\n            && (judged.publishes() || freed && readers.values().all(|r| r.accepted));'))
sub(C+'stay.rs',('        if !last {\n            apart = apart::broken(','''        if (!last || %s) && std::env::var_os("SLIP_NO_APART").is_none() {
            apart = apart::broken('''%(M%'lastapart')),('''            apart.clear();
        }
''','''            if %s {
                return None;
            }
            apart.clear();
        }
        if apart.is_empty() && %s {
            return None;
        }
'''%(M%'nofallback',M%'nowider')),
('''.filter(|_| ended)?;''','''.filter(|_| ended || %s)?;'''%(M%'early')))
sub(C+'apart.rs',('.filter(|_| !known)','.filter(|_| !known || %s)'%(M%'postalways')),
('''            for row in rows.get(&(&*at.0, at.1)).into_iter().flatten() {
''','''            let take = if %s { 1 } else { usize::MAX };
            for row in rows.get(&(&*at.0, at.1)).into_iter().flatten().take(take) {
'''%(M%'onerow')),
('''    for (&reader, place) in places''','''    if %s {
        for ((path, site), rows) in &rows {
            for key in rows.iter().flat_map(|row| Physical::rejoin(row, &stays)) {
                stay(key, "lookup_apart", &(path.to_vec(), *site), Digest([0; 32]));
            }
        }
    }
    for (&reader, place) in places'''%(M%'early')))
sub('slip_reduce/src/fold/physical.rs',('''        self.unresolved.extend(rows''','''        if %s {
            return;
        }
        self.unresolved.extend(rows'''%(M%'no39')))
sub('slip_refactor/src/relocate/holds.rs',('''== StmtKind::CXXForRangeStmt => {''','''== StmtKind::CXXForRangeStmt
                    && !%s =>
                {'''%(M%'forloc')))
sub('slip_digest/src/spelling/expansion.rs',('''        if got != want {
''','''        if got != want && !(got.1 == want.1 && %s) {
'''%(M%'overload')))
