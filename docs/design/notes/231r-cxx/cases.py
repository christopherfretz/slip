# Design 231r proofs. Each case: a body with @VT{...} marking the probed type.
# Rendered twice: <name>.cpp (VT macro: -DPROOF makes Chk fire on Base::X under -DB)
# and k/<name>.cpp (void_t<...> written directly, no macro, for Kiln dumps).
import re, subprocess, sys, os
G3 = "template <class T> struct G3 { G3(T) {} };\n"
PS = "template <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, @VT{typename T::X}> { static constexpr int v = 0; };\n"
CASES = [
# (name, frame, body)
("inst_class_default", "instantiation (control)", "template <class T, class = @VT{typename T::X}> struct CD {};\nCD<n::S> x;\n"),
("inst_alias_explicit_ag8", "instantiation (control, ag8)", G3 + "template <class T, class = @VT{typename T::X}> using GA3 = G3<T>;\nGA3<n::S> ga{n::S{}};\n"),
("ps_class", "partial match", PS + "int u = PS<n::S>::v;\n"),
("ps_var", "partial match", "template <class T, class = void> constexpr int pv = 0;\ntemplate <class T> constexpr int pv<T, @VT{typename T::X}> = 0;\nint u = pv<n::S>;\n"),
("ps_member", "partial match", "template <class Q> struct Host {\n  template <class T, class = void> struct PS { static constexpr int v = 0; };\n  template <class T> struct PS<T, @VT{typename T::X}> { static constexpr int v = 0; };\n};\nint u = Host<int>::PS<n::S>::v;\n"),
("ps_in_fn", "partial match", PS + "template <class U> int f() { return PS<U>::v; }\nint u = f<n::S>();\n"),
("ps_macro", "partial match (macro-written)", "#define MX(a) a\ntemplate <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, @VT{MX(typename T::X)}> { static constexpr int v = 0; };\nint u = PS<n::S>::v;\n"),
("dc_nttp_default", "default-arg check", "template <class T, @VT{typename T::X} *P = nullptr> struct DN {};\nDN<n::S> x;\n"),
("dc_ttp_default", "default-arg check + TTP match", "template <void *> struct Arg {};\ntemplate <class T, template <@VT{typename T::X} *> class TT = Arg> struct DT {};\nDT<n::S> x;\n"),
("ttp_head", "TTP match", "template <void *> struct Arg {};\ntemplate <class T, template <@VT{typename T::X} *> class TT> struct H {};\nH<n::S, Arg> h;\n"),
("ttp_arg_default", "TTP match (argument's default)", "template <class U, class = @VT{typename U::X}> struct Arg2 {};\ntemplate <template <class> class TT> struct H2 { TT<n::S> m; };\nH2<Arg2> h;\n"),
("bg_alias_default", "alias CTAD (V1)", G3 + "template <class T, class = @VT{typename T::X}> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n"),
("bg_ag1_requires", "alias CTAD (ag1)", G3 + "template <class T> requires (sizeof(@VT{typename T::X} *) > 0) using GA3 = G3<T>;\nGA3 ga{n::S{}};\n"),
("bg_ag2_nttp_default", "alias CTAD (ag2)", G3 + "template <class T, int N = sizeof(@VT{typename T::X} *)> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n"),
("bg_ag4_alias_of_alias", "alias CTAD (ag4)", G3 + "template <class T, class = @VT{typename T::X}> using GA3 = G3<T>;\ntemplate <class T> using GA4 = GA3<T>;\nGA4 ga{n::S{}};\n"),
("bg_ag6_rhs", "alias CTAD (ag6)", "template <class P1, class P2> struct G4 { G4(P2) {} };\ntemplate <class T> using GA4 = G4<@VT{typename T::X}, T>;\nGA4 g{n::S{}};\n"),
("bg_alias_concrete_guide", "building guides (alias makes a guide's name concrete)", "template <class T, class U> struct G5 { G5(T, U, void *) {} };\ntemplate <class T, class U> G5(T, U, @VT{typename T::X} *) -> G5<T, U>;\ntemplate <class U> using GA5 = G5<n::S, U>;\nGA5 g{n::S{}, 1, nullptr};\n"),
("bg_member_guide_outer", "building guides (member guide, outer args)", "template <class T> struct O {\n  template <class U> struct I { I(U, void *) {} };\n  template <class U> I(U, @VT{typename T::X} *) -> I<U>;\n};\nO<n::S>::I i{1, nullptr};\n"),
("bg_nested_implicit_outer", "building guides (nested implicit, outer args)", "template <class T> struct O2 {\n  template <class U> struct I { I(U, @VT{typename T::X} * = nullptr) {} };\n};\nO2<n::S>::I i{1};\n"),
("bg_implicit_default", "implicit guide default", "template <class T> struct D { template <class U, class = @VT{typename U::X}> D(T, U) {} };\nD d{1, n::S{}};\n"),
("bg_gic2", "implicit guide default, ctor never deduced (V2)", "template <class T> struct D { template <class U, class = @VT{typename U::X}> D(T, U) {} D(int, n::S) {} };\nD d{1, n::S{}};\n"),
("alias_reused", "reused alias specialisation", "template <class T> using RA = @VT{typename T::X} *;\nRA<n::S> a;\nRA<n::S> b;\n"),
("redecl_class_head", "redeclaration head", "template <class T, class = @VT{typename T::X}> struct RD;\ntemplate <class T, class> struct RD {};\nRD<n::S> x;\n"),
("redecl_fn_head", "redeclaration head", "template <class T, @VT{typename T::X} * = nullptr> int rf(T);\ntemplate <class T, @VT{typename T::X} *> int rf(T) { return 0; }\nint u = rf(n::S{});\n"),
("r3a_macro_explicit", "macro-written (MF1 r3a)", "#define MX(a) a\ntemplate <class T> struct G { explicit(sizeof(MX(@VT{typename T::X} *)) > 0) G(T) {} };\nG g{n::S{}};\n"),
("dc_nttp_default_raw", "default-arg check (NTTP type written directly)", "template <class T, @RAW{typename T::X} *P = nullptr> struct DN {};\nDN<n::S> x;\n"),
("redecl_fn_head_raw", "redeclaration head (NTTP type written directly)", "template <class T, @RAW{typename T::X} * = nullptr> int rf(T);\ntemplate <class T, @RAW{typename T::X} *> int rf(T) { return 0; }\nint u = rf(n::S{});\n"),
("redecl_member_tmpl_head", "redeclaration head (out-of-line member template)", "template <class P> struct C { template <class T, @RAW{typename T::X} *Q = nullptr> int g(T); };\ntemplate <class P> template <class T, @RAW{typename T::X} *Q> int C<P>::g(T) { return 0; }\nint u = C<int>{}.g(n::S{});\n"),
("redecl_noexcept", "redeclaration noexcept (Kiln: not covered yet)", "template <class T> int rn(T) noexcept(sizeof(@VT{typename T::X} *) > 0);\ntemplate <class T> int rn(T) noexcept(sizeof(@VT{typename T::X} *) > 0) { return 0; }\nint u = rn(n::S{});\n"),
("friend_fn_template", "friend function template in a class template (Kiln: not covered yet)", "template <class T> struct FH { template <class U> friend int ff(U, FH, @VT{typename T::X} * = nullptr) { return 0; } };\nint u = ff(1, FH<n::S>{});\n"),
("friend_fn_plain", "friend function defined in a class template", "template <class T> struct FH2 { friend int fg(FH2, @VT{typename T::X} * = nullptr) { return 0; } };\nint u = fg(FH2<n::S>{});\n"),
("ps_macro_twice", "partial match (macro-written twice: Kiln guesses)", "#define MX(a) a\ntemplate <class T, class = void, class = void> struct PS3 { static constexpr int v = 0; };\ntemplate <class T> struct PS3<T, @VT{MX(typename T::X)}, @VT{MX(typename T::X)}> { static constexpr int v = 0; };\nint u = PS3<n::S>::v;\n"),
]
def render(body, macro):
    if macro:
        body = re.sub(r'@RAW\{(.*?)\}', r'VT(\1)', body)
        return re.sub(r'@VT\{(.*?)\}', r'VT(\1)', body)
    body = re.sub(r'@RAW\{(.*?)\}', r'\1', body)
    return re.sub(r'@VT\{(.*?)\}', r'void_t<\1>', body)
KILN = '/build/slip-helper/fable-231r-kiln/target/release/kiln'
def clang(path, *d):
    r = subprocess.run(['/usr/bin/clang++-19','-std=c++20','-fsyntax-only',*d,path],capture_output=True,text=True)
    if r.returncode == 0: return 'ok'
    m = re.search(r'error: (.*)', r.stderr)
    return 'ERR: ' + (m.group(1)[:70] if m else '?')
def kiln(path, *f):
    r = subprocess.run([KILN,'-std=c++20','-fsyntax-only','-fkiln-dump-written-refs',*f,path],capture_output=True,text=True)
    return r.returncode, r.stdout, r.stderr
os.makedirs('k', exist_ok=True); os.makedirs('dump', exist_ok=True)
rows = []
for name, frame, body in CASES:
    open(f'{name}.cpp','w').write('#include "head.h"\n' + render(body, True))
    open(f'k/{name}.cpp','w').write('#include "../head.h"\n' + render(body, False))
    a = clang(f'{name}.cpp'); b = clang(f'{name}.cpp','-DB')
    pa = clang(f'{name}.cpp','-DPROOF'); pb = clang(f'{name}.cpp','-DPROOF','-DB')
    res = {}
    for tag, fl in (('off',[]),('keys',['-fkiln-written-ref-keys'])):
        rc, out, err = kiln(f'k/{name}.cpp', *fl)
        open(f'dump/{name}.{tag}.txt','w').write(out + ('\n--stderr--\n'+err if err else ''))
        xs = [l for l in out.splitlines() if re.search(r"'X' ->", l)]
        spec = sum(1 for l in xs if ' spec=' in l); key = sum(1 for l in xs if ' key=' in l)
        miss = sum(1 for l in out.splitlines() if l.startswith('spec-miss') or 'spec-miss' in l)
        res[tag] = (rc, spec, key, miss)
    rows.append((name, frame, a, b, pa, pb, res))
    print(f'{name:28s} clang A={a} B={b} PROOF A={pa} B={pb[:40]} | kiln rc={res["off"][0]} spec-rows={res["off"][1]} miss={res["off"][3]} | keys: key-rows={res["keys"][2]} miss={res["keys"][3]}')
