import re
p='relocate_render.rs'; s=open(p).read()
# helpers
a=s.index("/// Design 232r §5.5: extracts and folds `files` as [`converge`] does (each round's\n/// refusal pins added to the next) until the fold fails")
b=s.index("/// Byte offset of the `n`th (0-based) occurrence of `needle` in `src`.")
s=s[:a]+'''/// A copy of a content-keyed unit: its file relative to the case's tree, and its offset.
type At = (String, u64);

/// The using-directives the converged fold tied (`spec/migrate.md` §4.4): each group's
/// first staying copy, and the copies the tie holds.
fn ties_of(r: &Done) -> Vec<(At, Vec<At>)> {
    let root = format!("{}/", r.fx.tree.root().to_string_lossy());
    let rel = |(file, at): &(Vec<u8>, u64)| {
        let file = String::from_utf8_lossy(file);
        (file.strip_prefix(&root).unwrap_or_default().to_owned(), *at)
    };
    let ties = &r.out.directive_ties;
    ties.iter().map(|t| (rel(&t.staying), t.held.iter().map(&rel).collect())).collect()
}

/// The refusal kinds of each fold round, in file and block order.
fn kinds_of(r: &Done) -> Vec<Vec<BlockRefusalKind>> {
    r.rounds.iter().map(|round| round.iter().map(|s| s.kind).collect()).collect()
}

/// The namespace, `legacy` or `acme`, opened last before each copy of `needle` in an
/// image's text.
fn sides_of(post: &str, needle: &str) -> Vec<&'static str> {
    let side = |(at, _): (usize, &str)| {
        let open = |ns: &str| post[..at].rfind(&format!("namespace {ns}"));
        if open("acme") > open("legacy") { "acme" } else { "legacy" }
    };
    post.match_indices(needle).map(side).collect()
}

/// Asserts that a case ties no directive, and that the copies of `needle` in `rel`'s
/// image each went with their own block, to the namespaces `sides`.
fn assert_places(r: &Done, rel: &str, needle: &str, sides: &[&str]) {
    let post = post_of(r, rel);
    assert_eq!(sides_of(&post, needle), sides, "{rel}: `{needle}`:\\n{post}\\n{}", r.summary());
    assert_eq!(ties_of(r), [], "{}", r.summary());
}

'''+s[b:]
S={ # function -> (file, needle, sides)
'render_wp232_collision_static_assert_split_blocks':('x.h','static_assert(',['legacy','acme']),
'render_wp232_collision_asm_split_blocks':('x.h','asm(',['legacy','acme']),
'render_wp232_km2_collision_direct_asm_split_blocks':('x.h','asm(',['legacy','acme']),
'render_wp232_collision_consteval_split_blocks':('x.h','consteval {',['legacy','acme']),
'render_wp232r_collision_static_assert_root_with_directive':('x.h','static_assert(',['legacy','acme']),
'render_wp232r_var_static_assert_root_with_nested_directive':('x.h','static_assert(',['legacy','acme']),
'render_wp232r_var_static_assert_staying_root_with_directive_errors':('x.h','static_assert(',['legacy','acme']),
'render_wp232r_du_cross_root_control_no_directive':('x.h','static_assert(',['legacy','acme']),
'known_limit_wp232_included_unnamed_only_opening_self_collision':('in.inc','static_assert(',['legacy']),
}
parts=re.split(r'(?m)^(?=fn |pub\(crate\) fn )',s)
n=0
for i,q in enumerate(parts):
    m=re.match(r'fn (\w+)',q)
    if not m: continue
    name=m[1]
    pat=re.compile(r'    let \(staying, moving\) =\s*content_key_split_error(_std)?\((.*?)\);\n((?:    //[^\n]*\n)?(?:    let at = [^\n]*\n)?(?:    assert_eq!\((?:staying|moving|\(staying, moving\))[^\n]*\n)+)',re.S)
    k=0
    def rep(mm):
        global n; n+=1
        std,args,tail=mm[1],mm[2],mm[3]
        fn='run_c26_verify' if std else 'run'
        args=re.sub(r',\s*"c\+\+26",?\s*$','',args)
        call=f"    let r = {fn}({args});\n"
        if name=='render_wp232_collision_cross_file_and_empty_block' and 'wp232_coll_xfile' in args:
            return call+'    assert_places(&r, "a.h", "static_assert(", &["legacy"]);\n    assert_places(&r, "b.h", "static_assert(", &["acme"]);\n'
        if name=='mix': return call+'    let at = |n| ("x.h".to_owned(), nth_offset(x, "using namespace", n));\n    assert_eq!(ties_of(&r), [(at(0), vec![at(1)])], "{}", r.summary());\n    let post = post_of(&r, "x.h");\n    assert_eq!(sides_of(&post, "asm("), ["legacy", "acme"], "{post}");\n    assert_eq!(sides_of(&post, "static_assert("), ["legacy", "acme"], "{post}");\n'
        if name=='three_files': return call+'''    let at = nth_offset(ah, "using namespace ::ext;", 0);
    let copy = |file: &str| (file.to_owned(), at);
    assert_eq!(ties_of(&r), [(copy("a.h"), vec![copy("b.h"), copy("c.h")])], "{}", r.summary());
'''
        if '3copy_1_2' in args: return call+'    assert_eq!(ties_of(&r), [(at(0), vec![at(1), at(2)])], "{}", r.summary());\n'
        if name in S:
            f,nd,sd=S[name]
            return call+f'    assert_places(&r, "{f}", "{nd}", &[{", ".join(chr(34)+x+chr(34) for x in sd)}]);\n'
        at=re.search(r'    let at = .*\n',tail); at=at[0] if at else ''
        pair=re.search(r'assert_eq!\(\(staying, moving\), \((.*), (at\(\d\))\)\);',tail)
        if pair: A,B=pair[1],pair[2]
        else:
            A=re.search(r'assert_eq!\(staying, (.*)\);',tail)[1]; B=re.search(r'assert_eq!\(moving, (.*)\);',tail)[1]
        return call+at+f'    assert_eq!(ties_of(&r), [({A}, vec![{B}])], "{{}}", r.summary());\n'
    q2=pat.sub(rep,q)
    parts[i]=q2
s=''.join(parts)
print(n, s.count('content_key_split_error'), [m for m in re.findall(r'.*content_key_split.*',s)])
open(p,'w').write(s)
