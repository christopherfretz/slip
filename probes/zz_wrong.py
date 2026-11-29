# Apply naive edits to a case's pre/ or post/ image and see whether the fixture notices:
# a compile error / failed static_assert in some configuration, or a changed referent (zz_refs.analyse).
import os, sys, shutil, subprocess, importlib.util
sys.setrecursionlimit(100000)
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
from zz_common import tree, cmds
spec = importlib.util.spec_from_file_location('zr', os.path.join(HERE, 'zz_refs2_lib.py')); zr = importlib.util.module_from_spec(spec); spec.loader.exec_module(zr)
M = '/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b/tests/transform/migrate'
OUT = os.path.join(HERE, 'wrong')
R = lambda f, o, n: (f, o, n)
REN = lambda f='a.cpp', line='namespace legacy {': (f, line, line.replace('namespace legacy {','namespace acme {',1))
W = {
 'requalify-r1-readonly-user-refused': [('rename block, dep untouched', 'pre', [REN()])],
 'requalify-r1-readonly-template-adl-split-refused': [('rename block (Mine moves)', 'pre', [REN(), R('a.cpp','legacy::Mine{7}','acme::Mine{7}')])],
 'readonly-template-adl-split-refused': [
   ('hook and Mine both move', 'pre', [REN(), R('a.cpp','dep::call(legacy::Mine{8})','dep::call(acme::Mine{8})')]),
   ('Mine moves, hook stays (wrap)', 'pre', [R('a.cpp','namespace legacy {\nstruct Mine {\n  int v;\n};\n','namespace acme {\nstruct Mine {\n  int v;\n};\n} namespace legacy {\n'), R('a.cpp','dep::call(legacy::Mine{8})','dep::call(acme::Mine{8})')])],
 'requalify-r11-arrival-readonly-refused': [('move helper', 'pre', [REN()])],
 'requalify-r12-crossing': [('edit the body (#define NS acme::)', 'pre', [REN(), R('a.cpp','#define NS legacy::','#define NS acme::')])],
 'requalify-keep-vote-two-configurations': [
   ('keep as silence: legacy::X in both configurations', 'pre', [REN(), R('a.cpp','legacy::g()','acme::g()'), R('a.cpp','  return X;','  return legacy::X;')]),
   ('keep in both configurations (X unqualified)', 'pre', [REN(), R('a.cpp','legacy::g()','acme::g()')])],
 'adl-greedy-in-home-refused': [('plain move', 'pre', [REN(), R('a.cpp','lib::Vec<legacy::T>','lib::Vec<acme::T>')]),
   ('qualify acme::process(v)', 'pre', [REN(), R('a.cpp','lib::Vec<legacy::T>','lib::Vec<acme::T>'), R('a.cpp','return process(v)','return acme::process(v)')])],
 'shape-s01-vector-targ-arrival': [('qualify acme::process(v) (s01 POST)', 'pre', [REN(), R('a.cpp','lib::vector<legacy::T>','lib::vector<acme::T>'), R('a.cpp','return process(v)','return acme::process(v)')])],
 'adl-hidden-friend-refused': [('move g with the block', 'pre', [REN(), R('a.cpp','legacy::sub::g()','acme::sub::g()')])],
 'planted-swap-template': [('plain move', 'pre', [REN(), R('a.cpp','legacy::Derived a','acme::Derived a'), R('a.cpp','legacy::Derived b','acme::Derived b')])],
 'planted-to-string-template': [('plain move', 'pre', [REN(), R('a.cpp','legacy::Item','acme::Item')])],
 'planted-hash-value-template': [('plain move', 'pre', [REN(), R('a.cpp','legacy::Key','acme::Key')])],
 'operator-split-refused': [('move operator<<, caller stays (M4 wrap)', 'pre', [R('a.cpp','namespace legacy {\nconstexpr int operator<<','namespace acme {\nconstexpr int operator<<'), R('a.cpp','constexpr int caller()','} namespace legacy {\nconstexpr int caller()')])],
 'operator-hidden-by-nearer-namespace-refused': [('plain move', 'pre', [REN(), R('a.cpp','legacy::same(','acme::same(')])],
 'shape-s12-dep-operator-pattern': [('plain move', 'pre', [REN(), R('a.cpp','legacy::same(','acme::same(')])],
 'operator-builtin-greedy-refused': [('plain move', 'pre', [REN(), R('a.cpp','legacy::g()','acme::g()')])],
 'planted-greedy-operator-template': [('plain move', 'pre', [REN(), R('a.cpp','legacy::sum()','acme::sum()')])],
 'hazard-05-adl-operator-split': [('plain move', 'pre', [REN(), R('a.cpp','legacy::Val{3} == legacy::Val{3}','acme::Val{3} == acme::Val{3}')])],
 'operator-unknown-operand-refused': [('plain move, operand respelled', 'pre', [REN(), R('a.cpp','<< legacy::manip','<< acme::manip')])],
 'operator-udir-unknown-refused': [('plain move', 'pre', [REN(), R('a.cpp','legacy::Box{1}.check','acme::Box{1}.check'), R('a.cpp','legacy::Box{1} == legacy::Box{1}','acme::Box{1} == acme::Box{1}')])],
 'range-for-adl-begin-split-refused': [('plain move', 'pre', [REN(), R('a.cpp','legacy::Range r','acme::Range r')])],
 'binding-get-split-refused': [('plain move', 'pre', [REN(), R('a.cpp','tuple_size<legacy::Pair>','tuple_size<acme::Pair>'), R('a.cpp','tuple_element<I, legacy::Pair>','tuple_element<I, acme::Pair>'), R('a.cpp','legacy::Pair p','acme::Pair p')])],
 'friend-first-declaration-refused': [
   ('plain move, friend unqualified', 'pre', [REN('box.h'), R('obs1.cpp','legacy::Box','acme::Box')]),
   ('plain move, friend qualified legacy::probe', 'pre', [REN('box.h'), R('obs1.cpp','legacy::Box','acme::Box'), R('box.h','friend constexpr int probe(int);','friend constexpr int legacy::probe(int);')])],
 'using-decl-captured-refused': [('split the using-declaration', 'pre', [REN('a.cpp','namespace legacy {\nstruct B'), R('a.cpp','using legacy::f;','using legacy::f; using acme::f;')])],
 'hazard-13-readonly-macro-body-refused': [('plain move', 'pre', [REN()])],
 'shape-s09-macro-both': [('edit the body (#define QUAL(x) acme::x)', 'pre', [REN(), R('qual.h','legacy::x','acme::x')])],
 'dependent-found-set-stays-interim-refused': [('no edit (unqualified)', 'pre', [REN(), R('a.cpp','legacy::call(legacy::Mine{5})','acme::call(acme::Mine{5})')])],
 'dependent-split-refused': [
   ('no edit (Mine block moves, call stays)', 'pre', [REN('a.cpp','namespace legacy {\nstruct Mine'), R('a.cpp','legacy::call(legacy::Mine{2})','legacy::call(acme::Mine{2})')]),
   ('qualify legacy::helper', 'pre', [REN('a.cpp','namespace legacy {\nstruct Mine'), R('a.cpp','legacy::call(legacy::Mine{2})','legacy::call(acme::Mine{2})'), R('a.cpp','return helper(x);','return legacy::helper(x);')]),
   ('qualify acme::helper', 'pre', [REN('a.cpp','namespace legacy {\nstruct Mine'), R('a.cpp','legacy::call(legacy::Mine{2})','legacy::call(acme::Mine{2})'), R('a.cpp','return helper(x);','return acme::helper(x);')])],
 'dependent-split-context-moves-refused': [
   ('no edit (everything moves)', 'pre', [REN('a.cpp','namespace legacy {\nstruct Mine'), REN('a.cpp','namespace legacy {\ntemplate'), R('a.cpp','legacy::call(legacy::Dep{2})','acme::call(legacy::Dep{2})'), R('a.cpp','legacy::call(legacy::Mine{2})','acme::call(acme::Mine{2})')]),
   ('qualify legacy::helper', 'pre', [REN('a.cpp','namespace legacy {\nstruct Mine'), REN('a.cpp','namespace legacy {\ntemplate'), R('a.cpp','legacy::call(legacy::Dep{2})','acme::call(legacy::Dep{2})'), R('a.cpp','legacy::call(legacy::Mine{2})','acme::call(acme::Mine{2})'), R('a.cpp','return helper(x);','return legacy::helper(x);')]),
   ('qualify acme::helper', 'pre', [REN('a.cpp','namespace legacy {\nstruct Mine'), REN('a.cpp','namespace legacy {\ntemplate'), R('a.cpp','legacy::call(legacy::Dep{2})','acme::call(legacy::Dep{2})'), R('a.cpp','legacy::call(legacy::Mine{2})','acme::call(acme::Mine{2})'), R('a.cpp','return helper(x);','return acme::helper(x);')])],
 'dependent-adl-at-instantiation-refused': [
   ('qualify legacy::helper', 'pre', [REN(), R('a.cpp','return helper(x);','return legacy::helper(x);'), R('a.cpp','legacy::call(legacy::Dep{1})','acme::call(legacy::Dep{1})'), R('a.cpp','legacy::call(ext::Ext{2})','acme::call(ext::Ext{2})')]),
   ('no edit', 'pre', [REN(), R('a.cpp','legacy::call(legacy::Dep{1})','acme::call(legacy::Dep{1})'), R('a.cpp','legacy::call(ext::Ext{2})','acme::call(ext::Ext{2})')])],
 'dependent-uninstantiated-witness-interim-refused': [('no edit', 'pre', [REN()])],
 # verified cases: revert the special edit in post/
 'adl-callee-moves-arg-stays-qualified': [('fn(d) left unqualified', 'post', [R('a.cpp','return acme::fn(d);','return fn(d);')])],
 'hazard-03-adl-moved-callee-staying-arg': [('op(d) left unqualified', 'post', [R('a.cpp','return acme::op(d);','return op(d);')])],
 'adl-suppressed-by-object': [('tag(d) left unqualified', 'post', [R('a.cpp','return legacy::tag(d);','return tag(d);')])],
 'planted-cpo': [('cpo_fn(d) left unqualified', 'post', [R('a.cpp','return legacy::cpo_fn(d);','return cpo_fn(d);')])],
 'adl-greedy-elsewhere-qualified': [('process(d) left unqualified', 'post', [R('a.cpp','return legacy::process(d);','return process(d);')])],
 'hazard-04-adl-staying-callee-moved-arg': [('dep_fn(m) left unqualified', 'post', [R('a.cpp','legacy::dep_fn(m)','dep_fn(m)')])],
 'adl-home-is-associated-kept': [('qualify legacy::hook', 'post', [R('a.cpp','return hook(t);','return legacy::hook(t);')])],
 'adl-both-kept-by-context': [('qualify legacy::fn', 'post', [R('a.cpp','return fn(d);','return legacy::fn(d);')])],
 'adl-hidden-friend-greedy-kept': [('qualify acme::to_string', 'post', [R('a.cpp','static_assert(to_string(','static_assert(acme::to_string(')])],
 'operator-s4-stays-kept': [('S4 not applied + staying user added', 'pre', [REN(), R('a.cpp','  Dep a{2};\n  Dep b{3};','  legacy::Dep a{2};\n  legacy::Dep b{3};'), R('a.cpp','operator+(Dep a, Dep b)','operator+(legacy::Dep a, legacy::Dep b)'), R('a.cpp','legacy::caller()','acme::caller()'), R('a.cpp','== 5);','== 5);\nstatic_assert(legacy::Dep{1} + legacy::Dep{2} == 3);')]),('S4 not applied: operator+ moves with caller', 'pre', [REN(), R('a.cpp','  Dep a{2};\n  Dep b{3};','  legacy::Dep a{2};\n  legacy::Dep b{3};'), R('a.cpp','operator+(Dep a, Dep b)','operator+(legacy::Dep a, legacy::Dep b)'), R('a.cpp','legacy::caller()','acme::caller()')])],
 's4-assoc-namespace-not-side': [('S4 by same side: operator<< moves', 'post', [R('a.cpp','} namespace legacy {\nconstexpr Stream &operator<<(Stream &s, const acme::sub::Mine &) {\n  ++s.n;\n  return s;\n}\n','constexpr legacy::Stream &operator<<(legacy::Stream &s, const acme::sub::Mine &) {\n  ++s.n;\n  return s;\n}\n} namespace legacy {\n')])],
 'rangefor_begin': [('S4 not applied: begin/end move', 'pre', [REN(), R('a.cpp','begin(const DepRange &r)','begin(const legacy::DepRange &r)'), R('a.cpp','end(const DepRange &r)','end(const legacy::DepRange &r)'), R('a.cpp','  DepRange r{','  legacy::DepRange r{'), R('a.cpp','legacy::sum()','acme::sum()')])],
 's4-pointer-parameter': [('S4 not applied', 'pre', [REN(), R('a.cpp','(const Dep *d)','(const legacy::Dep *d)'), R('a.cpp','legacy::other()','acme::other()')])],
 's4-template-argument': [('S4 not applied', 'pre', [REN(), R('a.cpp','other::Box<Dep>','other::Box<legacy::Dep>'), R('a.cpp','legacy::other_fn()','acme::other_fn()')])],
 's4-dependency-template': [('S4 not applied', 'pre', [REN(), R('a.cpp','const DepBox<sub::Mine>','const legacy::DepBox<sub::Mine>'), R('a.cpp','legacy::DepBox<legacy::sub::Mine>','legacy::DepBox<acme::sub::Mine>')])],
 's4-use-holds-callee': [('S4 (b) not applied', 'pre', [REN(), R('a.cpp','hook(const Dep &d)','hook(const legacy::Dep &d)'), R('a.cpp','legacy::other()','acme::other()')])],
 's4-use-holds-function-template': [('S4 (b) not applied', 'pre', [REN(), R('a.cpp','legacy::other()','acme::other()')])],
 'hazard-06-dep-template-customisation-point': [('S4 not applied', 'pre', [REN(), R('a.cpp','hash_value(const Dep &d)','hash_value(const legacy::Dep &d)'), R('a.cpp','legacy::mover()','acme::mover()')])],
 's4-no-root-parameter-moves': [('S4 pins operator<< (stays)', 'post', [R('a.cpp','namespace acme {\nconstexpr int operator<<','namespace legacy {\nconstexpr int operator<<'), R('a.cpp','constexpr int use()','} namespace acme {\nconstexpr int use()')])],
 'udl-through-directive': [('directive kept', 'post', [R('a.cpp','using namespace acme::literals;','using namespace legacy::literals;')])],
 'shape-s05-externc-udl': [('directive kept', 'post', [R('a.cpp','using namespace acme::literals;','using namespace legacy::literals;')])],
 'directive-paired': [('no pair', 'post', [R('a.cpp','using namespace acme;\n','')]), ('retarget instead of pair', 'post', [R('a.cpp','using namespace legacy;\nusing namespace acme;\n','using namespace acme;\n')])],
 'directive-retargeted': [('directive kept', 'post', [R('a.cpp','using namespace acme;','using namespace legacy;')])],
 'directive-none-moves-untouched': [('pair anyway', 'post', [R('a.cpp','using namespace legacy;\n','using namespace legacy;\nusing namespace acme;\n')])],
 'requalify-r2c-directive': [('pair anyway', 'post', [R('a.cpp','using namespace legacy;\n','using namespace legacy;\nusing namespace acme;\n')])],
 'directive-destination-undeclared-qualifies': [('pair before acme is declared', 'pre', [R('a.cpp','using namespace legacy;\n','using namespace legacy;\nusing namespace acme;\n'), REN()])],
 'directive-captured-in-own-file-respelled': [('pair, helper() not respelled', 'post', [R('a.cpp','::helper()','helper()')])],
 'directive-block-scope-reach': [('pair at file scope', 'post', [R('a.cpp','  using namespace acme;\n',''), R('a.cpp','constexpr int f() {','using namespace acme;\nconstexpr int f() {')])],
 'using-decl-split': [('respell alone', 'post', [R('a.cpp','using legacy::f;\nusing acme::f;','using acme::f;')]), ('keep', 'post', [R('a.cpp','using legacy::f;\nusing acme::f;','using legacy::f;')])],
 'using-decl-respelled': [('keep', 'post', [R('a.cpp','using acme::Mine;','using legacy::Mine;')])],
 'using-decl-class-scope': [('keep using', 'post', [R('a.cpp','using acme::Base::f;','using legacy::Base::f;')])],
 'alias-retargeted': [('keep', 'post', [R('a.cpp','L = acme::sub','L = legacy::sub')])],
 'alias-kept': [('retarget', 'post', [R('a.cpp','L = legacy::sub','L = acme::sub')])],
 'alias-mixed-uses-respelled': [('retarget', 'post', [R('a.cpp','L = legacy::sub','L = acme::sub'), R('a.cpp','acme::sub::Mine','L::Mine')]), ('keep L::Mine', 'post', [R('a.cpp','acme::sub::Mine','L::Mine')])],
 'alias-in-moved-block-respelled-from-root': [('alias kept as bytes', 'post', [R('a.cpp','D = legacy::detail','D = detail'), R('a.cpp','acme::detail::X','D::X')])],
 'friend-qualified': [('keep legacy::', 'post', [R('a.cpp','friend struct acme::Ally;','friend struct legacy::Ally;')])],
 'friend-unqualified-redeclares': [('keep unqualified', 'post', [R('a.cpp','friend struct legacy::DepFriend;','friend struct DepFriend;')])],
 'friend-hidden-moves-with-class': [('qualify the friend', 'post', [R('a.cpp','friend constexpr int peek(Box b)','friend constexpr int acme::peek(Box b)')])],
 'hazard-10-friend-and-elaborated-spec': [('friend fixed, elaborated specifier left', 'post', [R('a.cpp','ok(struct legacy::DepFriend *p)','ok(struct DepFriend *p)')]), ('friend left', 'post', [R('a.cpp','friend struct legacy::DepFriend;','friend struct DepFriend;')])],
 'requalify-r2-local-scope-kept': [('qualify f()', 'post', [R('a.cpp','return f(); }','return legacy::Base::f(); }')])],
 'requalify-r10-root-shadowed': [('no leading ::', 'post', [R('a.cpp','::legacy::dep','legacy::dep')])],
 'requalify-r11-arrival-owned': [('helper() kept', 'post', [R('a.cpp','return ::helper();','return helper();')])],
 'requalify-r5-captured': [('helper() kept', 'post', [R('a.cpp','::helper()','helper()')])],
 'shape-s07-default-arg': [('qualify pick', 'post', [R('a.cpp','pick(acme::Tag{})','acme::pick(acme::Tag{})')])],
 'hazard-09-destination-collision-and-capture': [('Clash moves (S5 off)', 'post', [R('a.cpp','};\n} namespace acme {\n','};\n')]), ('helper() kept', 'post', [R('a.cpp','::helper()','helper()')])],
 's5-hidden-friend-against-object-pins-class': [('C moves', 'pre', [REN(), R('a.cpp','legacy::C{4}','acme::C{4}'), R('a.cpp','legacy::other()','acme::other()')])],
 's5-function-against-object-pinned': [('f moves', 'pre', [REN(), R('a.cpp','legacy::f(3)','acme::f(3)'), R('a.cpp','legacy::other()','acme::other()')])],
 's5-same-signature-pinned': [('compute moves', 'pre', [REN(), R('a.cpp','legacy::compute(3) == 4','acme::compute(3) == 4'), R('a.cpp','legacy::other()','acme::other()')])],
 's5-class-by-name': [('Widget moves', 'pre', [REN(), R('a.cpp','legacy::Widget{3}','acme::Widget{3}'), R('a.cpp','legacy::other()','acme::other()')])],
 's5-function-template-same-key-pinned': [('pick moves', 'pre', [REN(), R('a.cpp','legacy::pick(0)','acme::pick(0)'), R('a.cpp','legacy::other()','acme::other()')])],
}
import zz_wrong_extra
W.update(zz_wrong_extra.extra(R, REN))
W = {k: v for k, v in W.items() if v}
def compiles(case, root):
    errs = []
    for a in cmds(case, root):
        r = subprocess.run(['clang++-19', '-fsyntax-only'] + a, capture_output=True, text=True)
        if r.returncode:
            first = [l for l in r.stderr.splitlines() if 'error' in l][:1]
            errs.append((' '.join(x for x in a if x.startswith('-D')) or 'default') + ': ' + (first[0].split('error: ',1)[-1] if first else '?'))
    return errs
only = sys.argv[1:] or sorted(W)
for c in only:
    case = os.path.join(M, c)
    pre_root = tree(case, 'pre', os.path.join(OUT, '_ref'))
    for i, (name, base, edits) in enumerate(W[c]):
        d = tree(case, base, os.path.join(OUT, f'{c}.{i}'))
        bad = None
        for f, o, n in edits:
            p = os.path.join(d, f); s = open(p).read()
            if o not in s: bad = f'pattern not found in {f}: {o!r}'; break
            open(p, 'w').write(s.replace(o, n, 1))
        if bad: print(f'SETUP-ERR {c} [{name}] {bad}'); continue
        e = compiles(case, d)
        if e: print(f'CAUGHT(compile) {c} [{name}] {e[0][:160]}'); continue
        diffs = []
        for a, b in zip(cmds(case, pre_root), cmds(case, d)):
            A = zr.analyse(pre_root, a); B = zr.analyse(d, b)
            if A != B: diffs.append(sorted(set(A) ^ set(B), key=str)[:2])
        print(f'{"CAUGHT(referent)" if diffs else "UNNOTICED"} {c} [{name}] {str(diffs)[:300] if diffs else ""}')
