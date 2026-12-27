import re
p='relocate_render.rs'; s=open(p).read()
# round helpers: "assert_eq!(fold_rounds(<args>), vec![Round::Refused(X), ...]);" followed by a run of the same case
pat=re.compile(r'    assert_eq!\(\n        fold_rounds\((.*?)\),\n        (vec!\[.*?\])\n    \);\n',re.S)
def conv(v): 
    v=re.sub(r'Round::Refused\((vec!\[.*?\])\)',r'\1',v,flags=re.S)
    return v[3:] if v.startswith('vec![') else v
out=[];pos=0;c=0
for m in pat.finditer(s):
    out.append(s[pos:m.start()]); pos=m.end(); c+=1
    check=f"    assert_eq!(kinds_of(&r), {conv(m[2])}, \"{{}}\", r.summary());\n"
    if 'wp232_coll_macro' in m[1]:
        out.append(f"    let r = run({m[1]});\n"+check); continue
    rest=re.match(r'    let r = run\(.*?\);\n',s[pos:],re.S)
    out.append(rest[0]+check); pos+=rest.end()
out.append(s[pos:]); s=''.join(out)
print(c)
for a,b in [
('''    let rounds =
        fold_rounds("wp243_true_behind", &files, &one("m.cpp"), "stay legacy::S\\nstay legacy::P\\n");
    assert_eq!(
        rounds,
        [
            // WP-252: the staying `P` lies in the refused span, so rule H-F refuses
            // its root too (its pins are the span's mover `Q`: same cure).
            Round::Refused(vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody]),
            Round::Split(
                ("x.h".to_owned(), nth_offset(x, "SM }", 0)),
                ("x.h".to_owned(), nth_offset(x, "static_assert(", 1)),
            ),
        ]
    );
''','''    let r = run("wp243_true_behind", &files, &one("m.cpp"), "stay legacy::S\\nstay legacy::P\\n");
    // WP-252: the staying `P` lies in the refused span, so rule H-F refuses its root
    // too (its pins are the span's mover `Q`: same cure).
    let refused = vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody];
    assert_eq!(kinds_of(&r), [refused, vec![]], "{}", r.summary());
    assert_places(&r, "x.h", "SM }", &["legacy"]);
    assert_places(&r, "x.h", "static_assert(sizeof(int) >= 2); constexpr", &["acme"]);
'''),
('''    let rounds =
        fold_rounds("wp243_true_beside", &files, &one("m.cpp"), "stay legacy::S\\nstay legacy::P\\n");
    let at = |n| nth_offset(x, "static_assert(", n);
    assert_eq!(
        rounds,
        [
            // WP-252: the staying `P` lies in the refused span, so rule H-F refuses
            // its root too (its pins are the span's mover `Q`: same cure).
            Round::Refused(vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody]),
            Round::Split(("x.h".to_owned(), at(0)), ("x.h".to_owned(), at(1))),
        ]
    );
''','''    let r = run("wp243_true_beside", &files, &one("m.cpp"), "stay legacy::S\\nstay legacy::P\\n");
    // WP-252: the staying `P` lies in the refused span, so rule H-F refuses its root
    // too (its pins are the span's mover `Q`: same cure).
    let refused = vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody];
    assert_eq!(kinds_of(&r), [refused, vec![]], "{}", r.summary());
    assert_places(&r, "x.h", "static_assert(", &["legacy", "acme"]);
'''),
]:
    assert s.count(a)==1,a[:60]; s=s.replace(a,b)
a=s.index('    let rounds = fold_rounds(\n        "wp243_both_in_refused"'); b=s.index('}\n',s.index('    );\n}\n',a)+0)
s=s[:a]+'''    let r = run(
        "wp243_both_in_refused",
        &files,
        &one("m.cpp"),
        "stay legacy::inner::S\\nstay legacy::inner::P\\n",
    );
    // WP-252: the staying `P` lies in each refused span, so rule H-F refuses each root
    // too (its pins are the span's mover `Q`: same cure).
    let refused =
        vec![IS, BlockRefusalKind::StayNotHonoured, BlockRefusalKind::StayNotHonoured, IS];
    assert_eq!(kinds_of(&r), [refused, vec![]], "{}", r.summary());
    assert_eq!(post_of(&r, "pq.inc"), inc, "{}", r.summary());
    assert_places(&r, "x.h", "static_assert(", &["acme"]);
'''+s[b:]
a=s.index('    let rounds = fold_rounds("wp243_two_tus"'); b=s.index('}\n',s.index('    );\n}\n',a))
s=s[:a]+'''    let r = run("wp243_two_tus", &files, &obs, "stay legacy::S\\nstay legacy::P\\n");
    // WP-252: the staying `P` lies in the refused span, so rule H-F refuses its root
    // too (its pins are the span's mover `Q`: same cure).
    let refused = vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody];
    assert_eq!(kinds_of(&r), [refused, vec![]], "{}", r.summary());
    assert_places(&r, "x.h", "static_assert(", &["legacy"]);
    assert_places(&r, "y.h", "static_assert(", &["acme"]);
'''+s[b:]
open(p,'w').write(s)
