"""Check the records that Rule S reads without involving the digest or CLI.

Run under Python 3 from the repo root, passing the path to a Cargo target's
debug/deps containing one build of each Kiln library. Set ALL=1 to also
print identifiers outside the pack model.
"""
from collections import Counter
import sys
import tempfile
from pathlib import Path
import subprocess

cases = {
    "auto": "template<class U> int f(int a) { auto g = [](auto...) {return 0;}; return a; } int b = f<int>(1);",
    "tpl": "template<class U> int f(int a) { auto g = []<class...>() {return 0;}; return a; } int b = f<int>(1);",
    "binding": "struct X{int x,y;}; template<class U> int f(int a) {auto [...xs] = X{}; return a;} int b = f<int>(1);",
    "binding-type": "template<class...> struct list {}; struct X{int x,y;}; template<class U> int f(int a) {auto [...xs] = X{}; list<decltype(xs)...> l; return a;} int b = f<int>(1);",
    "capture": "template<class...T> int f(int a,T...ts){auto g=[...xs=ts]{return sizeof...(xs);}; return a;} int b = f(1,2,3);",
    "macro-body": "#define N sizeof...(T)\ntemplate<class...T> int f(int a){return a + N;} int b = f<int>(1);",
    "macro-arg": "#define N(x) sizeof...(x)\ntemplate<class...T> int f(int a){return a + N(T);} int b = f<int>(1);",
    "sizeof": "template<class...T> int f(int a){return sizeof...(T);} int b = f<int>(1);",
    "type-index": "template<class...T> int f(int a){using U=T...[0];return a;} int b = f<int>(1);",
    "type-only": "template<class...> struct list {};template<class...T> int f(int a){list<T...> v;return a;} int b = f<int>(1);",
    "class": "template<class...> struct list {};template<class...T> struct C{int f(int a){list<T...> v;return a;}}; int b = C<int>{}.f(1);",
    "arg-only": "template<class...T> int f(int a, int n=sizeof...(T)){return a;} int b = f<int>(1);",
    "requires": "template<class...T> int f(int a) requires(sizeof...(T)>0) {return a;} int b = f<int>(1);",
    "noexcept": "template<class...T> int f(int a) noexcept(sizeof...(T)>0) {return a;} int b = f<int>(1);",
    "trailing": "template<class...T> auto f(int a)->decltype(sizeof...(T)) {return a;} int b=f<int>(1);",
    "lambda-pack": "template<class...T> int f(int a){auto g=[](T...){return 0;};return a;} int b=f<int>(1);",
    "named-template": "template<class...T> int f(int a){auto g=[]<class...U>(){return 0;};return a;} int b=f<int>(1);",
    "sibling": "template<class...T> int f(int a){auto g=[](auto x){return x;};return a;} int b = f<int>(1);",
    "template-template": "template<class T> struct X {}; template<template<class> class...T> int f(int a){ return a + (sizeof(T<int>) + ...); } int b = f<X>(1);",
    "template-template-index": "template<class T> struct X {}; template<template<class> class...T> int f(int a){ return a + sizeof...(T); } int b = f<X>(1);",
    "non-type-index": "template<int...N> int f(int a) { return a+N...[0]; } int y=f<2,3>(1);",
    "type-index-qual": "struct X{static constexpr int i=1;}; template<class... T> int f(int a){return T...[0]::i + a;} int y=f<X>(1);",
    "qualified-type": "struct X{using I=int;}; template<class...T> int f(int a) {return (sizeof(typename T::I) + ...)+a; } int y=f<X>(1);",
    "dependent-value": "struct X{static constexpr int i=1;}; template<class...T> int f(int a) {return (T::i + ...)+a; } int y=f<X>(1);",
    "using": "struct X{static int i;}; template<class...T> int f(int a){struct L:T...{using T::i...;};return a;} int b=f<X>(1);",
    "alias": "template<class...T> struct L{};template<class...T> int f(int a){using A=L<T...>;return a;} int b=f<int>(1);",
    "alias-external": "template<class...T> struct L{};template<class...T> struct C{using A=L<T...>;int f(int a){A l;return a;}};int b=C<int>{}.f(1);",
    "variable-template": "template<class> constexpr int v=1; template<class...T> int f(int a){return (v<T>+...) + a;} int b=f<int>(1);",
    "local-class": "template<class...T> int f(int a){struct L{int g(){return sizeof...(T);}}; return a;} int b=f<int>(1);",
    "implicit-capture": "template<class...T> int f(int a,T...ts){auto g=[=]{return (ts + ...);};return a;} int b=f(1,2);",
    "capture-unused": "template<class...T> int f(int a,T...ts){auto g=[ts...]{return 0;};return a;} int b=f(1,2);",
    "binding-capture": "struct X{int x,y;}; template<class U> int f(int a){auto [...xs]=X{};auto g=[xs...]{return 0;};return a;} int b=f<int>(1);",
    "binding-index": "struct X{int x,y;}; template<class U> int f(int a){auto [...xs]=X{};return a + xs...[0];} int b=f<int>(1);",
    "capture-nested": "template<class...T> int f(int a,T...ts){auto g=[...xs=ts]{return [&]{return (0+...+xs);};};return a;} int b=f(1,2);",
    "init-no-param": "template<class...T> int f(int a){auto g=[...xs=T{}]{return 0;};return a;} int b=f<int>(1);",
    "ctor": "template<class...T> struct C{int n;C(int a):n(sizeof...(T)) {++a;}}; C<int> c(1);",
    "generic-lambda": "template<class...T> int f(int a){auto g=[](auto x){return x+sizeof...(T);};return a;} int b=f<int>(1);",
    "generic-lambda-trailing": "template<class...T> int f(int a){auto g=[](auto x)->decltype(sizeof...(T)){return x;};return a;} int b=f<int>(1);",
    "requires-nested": "template<class...T> int f(int a){constexpr bool b=requires {requires sizeof...(T)>0;};return a;} int b=f<int>(1);",
    "constrained-param": "template<class T>concept C=true;template<C...T>int f(int a){return sizeof...(T)+a;} int b=f<int>(1);",
    "class-nttp": "template<int...N> struct C{int f(int a){return a+(N+...);}};int b=C<1>{}.f(1);",
    "decltype-nttp": "template<class...>struct L{};template<auto... N> int f(int a){L<decltype(N)...> l;return a;}int b=f<1>(1);",
    "attr": "template<class...T> int f(int a){alignas(T...) char x;return a;}int b=f<int>(1);",
    "discarded": "template<class...T> int f(int a){if constexpr(false) { return sizeof...(T); } return a;} int b=f<int>(1);",
    "nested-friend": "template<class...T> struct S{friend int f(S s,int a){return sizeof...(T)+a;}}; int b=f(S<int>{},1);",
    "generic-auto-unrelated": "void h(auto...); template<class U> int f(int a) { return a; } int b = f<int>(1);",
    "generic-ellipsis-ref": "template<class X> int f(int a) {auto g=[](auto&&...){return 1;};return a;}int y=f<int>(1);",
    "generic-template-unnamed": "template<class X> int f(int a) {auto g=[]<int...>(){return 1;};return a;}int y=f<int>(1);",
    "generic-template-template": "template<class X> int f(int a) {auto g=[]<template<class> class...>(){return 1;};return a;}int y=f<int>(1);",
    "generic-pack-array": "template<class X> int f(int a) {auto g=[](auto (&...xs)[2]){return sizeof...(xs);};return a;}int y=f<int>(1);",
    "generic-pack-member": "template<class X> int f(int a) {auto g=[](auto X::*...xs){return sizeof...(xs);};return a;} struct S{}; int y=f<S>(1);",
    "generic-pack-fn": "template<class X> int f(int a) {auto g=[](auto (*...xs)(int)){return sizeof...(xs);};return a;} int y=f<int>(1);",
    "generic-concept-pack": "template<class T>concept C=true;template<class X> int f(int a){auto g=[](C auto...){return 1;}; return a;} int b=f<int>(1);",
    "ctor-base": "struct A{};template<class...T> struct C:T...{C(int a):T()... {++a;}}; C<A> c(1);",
    "ctor-inherited": "struct A{A(int);};template<class...T> struct C:T...{using T::T...;}; C<A> c(1);",
    "nested-access": "template<class...T> struct C{int f(int a){struct S{int n=sizeof...(T);};return a;}}; int b=C<int>{}.f(1);",
    "partial-alias": "template<int>struct X{};template<class...T> int f(int a){using A=X<sizeof...(T)>;return a;} int b=f<int>(1);",
    "noexcept-builtin": "template<class...T> int f(int a){(void)noexcept((T{} + ...));return a;} int b=f<int>(1);",
    "nttp-object": "struct C {int n;};template<C...X> int f(int a){return a+(X.n + ...);} int b=f<C{2}>(1);",
    "lambda-expression-expansion": "template<class...T> int f(int a){(void)([] {return T{};}() + ...);return a;} int b=f<int>(1);",
    "macro-paste": "#define CAT(x,y) x##y\ntemplate<class...Ts> int f(int a){return sizeof...(CAT(T,s))+a;} int b=f<int>(1);",
    "macro-replay": "#define M(x) x+x\ntemplate<class...T> int f(int a){return M(sizeof...(T))+a;} int b=f<int>(1);",
    "macro-template-name": "#define N T\ntemplate<class...T> int f(int a){return sizeof...(N)+a;} int b=f<int>(1);",
    "empty-packs": "template<class...T> int f(int a){return sizeof...(T)+a;} int b=f<>(1);",
    "empty-capture": "template<class...T> int f(int a,T...ts){auto g=[...xs=ts]{return 1;};return a;} int b=f<>(1);",
    "empty-binding": "struct X{int x;}; template<class U> int f(int a){auto [x,...xs]=X{};return a;} int b=f<int>(1);",
}

# Each group gives the ordered roles of the pack names in each source.
groups = {
    "": """auto tpl binding named-template sibling generic-auto-unrelated
        generic-ellipsis-ref generic-template-unnamed generic-template-template
        generic-concept-pack empty-binding""",
    "Expr": """binding-type macro-body macro-arg sizeof arg-only requires noexcept
        trailing template-template-index non-type-index local-class binding-capture
        binding-index ctor generic-lambda generic-lambda-trailing requires-nested
        constrained-param class-nttp decltype-nttp discarded nested-friend
        generic-pack-array generic-pack-member generic-pack-fn nested-access
        partial-alias nttp-object macro-paste macro-template-name empty-packs""",
    "Type": """type-index type-only class lambda-pack alias alias-external
        variable-template init-no-param attr noexcept-builtin lambda-expression-expansion""",
    "Nns": "type-index-qual qualified-type dependent-value",
    "Template": "template-template",
    "Type Expr Expr": "capture capture-nested",
    "Type Expr": "implicit-capture capture-unused empty-capture",
    "Base Nns": "using ctor-inherited",
    "Base MemInit": "ctor-base",
    "Expr Expr": "macro-replay",
}
expected = {name: roles.split() for roles, names in groups.items() for name in names.split()}
assert expected.keys() == cases.keys()


def run(out, deps):
    command = ["rustc", "--edition=2024", "-C", "debuginfo=0", "-L", f"dependency={deps}"]
    for lib in ["kiln_ast", "kiln_diag", "kiln_parse", "kiln_sema", "kiln_source"]:
        path, = deps.glob(f"lib{lib}-*.rlib")
        command.extend(["--extern", f"{lib}={path}"])
    command.extend([Path(__file__).with_name("pack-rows.rs"), "-o", out / "rows"])
    subprocess.run(command, check=True)
    for name, src in cases.items():
        (out / f"{name}.cpp").write_text(src + "\n")
    result = subprocess.check_output(
        ["./rows", *[f"{name}.cpp" for name in cases]], cwd=out, text=True
    )
    print(result, end="")
    decls = Counter()
    refs = {name: [] for name in cases}
    for line in result.splitlines():
        if not line.startswith(" "):
            name = line.split(".cpp")[0]
        elif "pack true" in line:
            parts = line.split()
            if parts[0] == "ref":
                refs[name].append(parts[1])
            if parts[0] == "decl":
                decls[parts[2]] += 1
    for name in cases:
        assert refs[name] == expected[name], (name, refs[name], expected[name])
    assert decls == dict(TemplateTypeParm=68, ParmVar=32, Field=7, Binding=5, Var=4,
                         NonTypeTemplateParm=6, TemplateTemplateParm=4), decls
    print(f"{len(cases)} programs, {sum(decls.values())} positioned declarations, "
          f"{sum(map(len, refs.values()))} positioned references")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp), Path(sys.argv[1]))
