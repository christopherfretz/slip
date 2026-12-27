D='template <class T> constexpr int hit(T) { return 1; }\n'
Pre='namespace legacy { struct E { int v; }; }\nint u() { return legacy::E{7}.v; }\n'
def m(body): return (D,Pre+body+'int main() { return u(); }\n')
P={
'tmpl_lambda_req':m('template <class T> auto w(T t) { return [](T) requires (requires { hit(T{}); }) { return 0; }(t); }\nint x = w(1);\n'),
'tmpl_lambda_trait':m('template <class T> auto w(T t) { return [](T) requires (sizeof(T) == 4) { return 0; }(t); }\nint x = w(1);\n'),
'tmpl_lambda_name':m('template <class T> inline constexpr bool ok = true;\ntemplate <class T> auto w(T t) { return [](T) requires ok<T> { return 0; }(t); }\nint x = w(1);\n'),
'tmpl_lambda_body':m('template <class T> auto w(T t) { return [](T a) { return hit(a); }(t); }\nint x = w(1);\n'),
'tmpl_lambda_noexc':m('template <class T> auto w(T t) { return [](T a) noexcept(noexcept(hit(T{}))) { return 0; }(t); }\nint x = w(1);\n'),
'tmpl_lambda_ret':m('template <class T> auto w(T t) { return [](T a) -> decltype(hit(T{})) { return 0; }(t); }\nint x = w(1);\n'),
'gen_lambda_req':m('template <class T> inline constexpr bool ok = true;\nint x = [](auto a) requires ok<decltype(a)> { return 0; }(1);\n'),
'tmpl_gen_lambda_req':m('template <class T> inline constexpr bool ok = true;\ntemplate <class T> auto w(T t) { return [](auto a) requires ok<T> { return 0; }(t); }\nint x = w(1);\n'),
'uncalled':m('template <class T> inline constexpr bool ok = true;\ntemplate <class T> auto w(T t) { return [](T) requires ok<T> { return 0; }(t); }\n'),
'member_req':m('template <class T> inline constexpr bool ok = true;\ntemplate <class T> struct S { int f() requires ok<T> { return 0; } };\nint x = S<int>().f();\n'),
}
