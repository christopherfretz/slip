p='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c/crates/slip_digest/src/reach.rs'
s=open(p).read()
a="""                if is_friend {
                    continue;
                }"""
b="""                if is_friend {
                    if std::env::var_os("ZZ_SKIPDUMP").is_some() {
                        let p = sm.line_col(sm.expansion_loc(n.loc())).map(|p| ((w.subject_path)(p.file), p.line, p.col));
                        eprintln!("ZZFRIENDSKIP d{} {:?} {:?}", d.index(), n.kind(), p.map(|(f, l, c)| (String::from_utf8_lossy(&f).into_owned(), l, c)));
                    }
                    continue;
                }
                if std::env::var_os("ZZ_SKIPDUMP").is_some() {
                    let p = sm.line_col(sm.expansion_loc(n.loc())).map(|p| ((w.subject_path)(p.file), p.line, p.col));
                    eprintln!("ZZSKIP d{} {:?} {:?} rows={}", d.index(), n.kind(), p.map(|(f, l, c)| (String::from_utf8_lossy(&f).into_owned(), l, c)), ast.decl_extents.rows_of(d).count());
                }"""
assert s.count(a)==1
s=s.replace(a,b)
open(p,'w').write(s)
print("ok")
