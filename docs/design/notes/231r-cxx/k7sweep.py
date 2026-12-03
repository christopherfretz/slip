# K7 sweep: an instantiation-dependent, non-dependent construct (CWG1558: void_t<typename T::Nope>)
# in each position; clang 19 rejects (or SFINAEs) every one. Where Kiln accepts, Kiln never
# substituted the construct, so no written-ref row or miss can exist for the names in it.
import subprocess
I='void_t<typename T::Nope>'
P=[
('nttp_type_class', f'template <class T, {I} *P = nullptr> struct W {{}};\nW<n::S> w;'),
('nttp_type_fn', f'template <class T, {I} * = nullptr> constexpr int f(T) {{ return 1; }}\nconstexpr int f(...) {{ return 2; }}\nstatic_assert(f(n::S{{}}) == 2);'),
('nttp_type_pack_fn', f'template <class T, {I} *...Ps> constexpr int f(T) {{ return 1; }}\nconstexpr int f(...) {{ return 2; }}\nstatic_assert(f(n::S{{}}) == 2);'),
('nttp_type_var', f'template <class T, {I} *P = nullptr> int v = 0;\nint u = v<n::S>;'),
('nttp_type_alias', f'template <class T, {I} *P = nullptr> using A = T;\nA<n::S> a;'),
('nttp_type_member_tmpl', f'struct H {{ template <class T, {I} *P = nullptr> int g(T) {{ return 0; }} }};\nint u = H{{}}.g(n::S{{}});'),
('nttp_type_concept', f'template <class T, {I} *P = nullptr> concept C = true;\nstatic_assert(C<n::S>);'),
('noexcept_fn', f'template <class T> int f(T) noexcept(sizeof({I} *) > 0) {{ return 0; }}\nint u = f(n::S{{}});'),
('noexcept_member', f'template <class T> struct W {{ int m() noexcept(sizeof({I} *) > 0) {{ return 0; }} }};\nint u = W<n::S>{{}}.m();'),
('explicit_ctor', f'template <class T> struct W {{ explicit(sizeof({I} *) > 0) W(T) {{}} }};\nW<n::S> w{{n::S{{}}}};'),
('explicit_ctor_tmpl', f'struct W {{ template <class T> explicit(sizeof({I} *) > 0) W(T) {{}} }};\nW w{{n::S{{}}}};'),
('requires_fn', f'template <class T> requires (sizeof({I} *) > 0) constexpr int f(T) {{ return 1; }}\nconstexpr int f(...) {{ return 2; }}\nstatic_assert(f(n::S{{}}) == 2);'),
('requires_trailing_member', f'template <class T> struct W {{ constexpr int m() requires (sizeof({I} *) > 0) {{ return 1; }} constexpr int m(...) {{ return 2; }} }};\nstatic_assert(W<n::S>{{}}.m() == 2);'),
('requires_class', f'template <class T> requires (sizeof({I} *) > 0) struct W {{}};\nW<n::S> w;'),
('concept_body', f'template <class T> concept C = sizeof({I} *) > 0;\nstatic_assert(!C<n::S>);'),
('static_assert_class', f'template <class T> struct W {{ static_assert(sizeof({I} *) > 0); }};\nW<n::S> w;'),
('static_assert_fn', f'template <class T> int f(T) {{ static_assert(sizeof({I} *) > 0); return 0; }}\nint u = f(n::S{{}});'),
('alignas_member', f'template <class T> struct W {{ alignas(sizeof({I} *)) char c; }};\nW<n::S> w;'),
('bitfield_width', f'template <class T> struct W {{ int b : sizeof({I} *); }};\nW<n::S> w;'),
('enumerator_init', f'template <class T> struct W {{ enum E {{ e = sizeof({I} *) }}; }};\nint u = W<n::S>::e;'),
('enum_underlying', f'template <class T> struct W {{ enum E : decltype(sizeof({I} *)) {{ e }}; }};\nint u = W<n::S>::e;'),
('nsdmi', f'template <class T> struct W {{ int m = sizeof({I} *); }};\nW<n::S> w;'),
('default_fn_arg', f'template <class T> int f(T, int = sizeof({I} *)) {{ return 0; }}\nint u = f(n::S{{}});'),
('fn_param_type', f'template <class T> constexpr int f(T, {I} * = nullptr) {{ return 1; }}\nconstexpr int f(...) {{ return 2; }}\nstatic_assert(f(n::S{{}}) == 2);'),
('fn_param_array_bound', f'template <class T> constexpr int f(T, int a[sizeof({I} *)] = nullptr) {{ return 1; }}\nconstexpr int f(...) {{ return 2; }}\nstatic_assert(f(n::S{{}}) == 2);'),
('return_type', f'template <class T> constexpr {I} *f(T) {{ return nullptr; }}\nconstexpr int f(...) {{ return 2; }}\nstatic_assert(f(n::S{{}}) == 2);'),
('base_arg', f'template <int> struct B {{}};\ntemplate <class T> struct W : B<sizeof({I} *)> {{}};\nW<n::S> w;'),
('member_type', f'template <class T> struct W {{ {I} *p; }};\nW<n::S> w;'),
('member_typedef', f'template <class T> struct W {{ using t = {I} *; }};\nW<n::S> w;'),
('member_tmpl_arg', f'template <int> struct B {{}};\ntemplate <class T> struct W {{ B<sizeof({I} *)> m; }};\nW<n::S> w;'),
('var_tmpl_type', f'template <class T> {I} *v = nullptr;\nvoid *u = v<n::S>;'),
('var_tmpl_init', f'template <class T> int v = sizeof({I} *);\nint u = v<n::S>;'),
('if_constexpr', f'template <class T> int f(T) {{ if constexpr (sizeof({I} *) > 0) return 1; return 0; }}\nint u = f(n::S{{}});'),
('alias_rhs', f'template <class T> using A = {I} *;\nA<n::S> a;'),
('conversion_type', f'template <class T> struct W {{ operator {I} *() {{ return nullptr; }} }};\nW<n::S> w;'),
('lambda_param', f'template <class T> int f(T) {{ auto l = []({I} *p = nullptr) {{ return 0; }}; return l(); }}\nint u = f(n::S{{}});'),
('class_default_targ', f'template <class T, class = {I}> struct W {{}};\nW<n::S> w;'),
('class_default_nttp', f'template <class T, int N = sizeof({I} *)> struct W {{}};\nW<n::S> w;'),
('partial_spec_arg', f'template <class T, class = void> struct W {{ static constexpr int v = 1; }};\ntemplate <class T> struct W<T, {I}> {{ static constexpr int v = 2; }};\nstatic_assert(W<n::S>::v == 1);'),
('partial_spec_nttp_arg', f'template <class T, int = sizeof(void *)> struct W {{ static constexpr int v = 1; }};\ntemplate <class T> struct W<T, sizeof({I} *)> {{ static constexpr int v = 2; }};\nstatic_assert(W<n::S>::v == 1);'),
('ttp_head_nttp', f'template <void *> struct Arg {{}};\ntemplate <class T, template <{I} *> class TT> struct W {{}};\nW<n::S, Arg> w;'),
('guide_param', f'template <class T> struct W {{ W(T, void *) {{}} }};\ntemplate <class T> W(T, {I} *) -> W<T>;\ntemplate <class T> W(T, ...) -> W<int>;\nW w{{n::S{{}}, nullptr}};'),
('friend_decl', f'template <class T> struct W {{ friend int fr(W, {I} * = nullptr) {{ return 0; }} }};\nint u = fr(W<n::S>{{}});'),
('using_alias_member_fn_ret', f'template <class T> struct W {{ {I} *m() {{ return nullptr; }} }};\nW<n::S> w;'),
('decltype_noexcept_expr', f'template <class T> int f(T) {{ return noexcept({I}()) ? 1 : 0; }}\nint u = f(n::S{{}});'),
('new_array_bound', f'template <class T> int *f(T) {{ return new int[sizeof({I} *)]; }}\nint *u = f(n::S{{}});'),
('case_label', f'template <class T> int f(T, int x) {{ switch (x) {{ case sizeof({I} *): return 1; }} return 0; }}\nint u = f(n::S{{}}, 1);'),
('attr_assume_aligned', f'template <class T> struct W {{ int a[sizeof({I} *)]; }};\nW<n::S> w;'),
]
K='/build/slip-helper/fable-231r-kiln/target/release/kiln'
div=[]
for name, body in P:
    p=f'k7/{name}.cpp'; open(p,'w').write('#include "../head.h"\n'+body+'\n')
    c=subprocess.run(['/usr/bin/clang++-19','-std=c++20','-fsyntax-only',p],capture_output=True).returncode!=0
    k=subprocess.run([K,'-std=c++20','-fsyntax-only',p],capture_output=True).returncode!=0
    tag='' if c==k else '<== DIVERGES'
    if c!=k: div.append(name)
    print(f'{name:28s} clang={"rejects" if c else "accepts"} kiln={"rejects" if k else "accepts"} {tag}')
print('diverging:', len(div), 'of', len(P), ':', ' '.join(div))
