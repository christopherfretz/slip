import sys, os
tx="typename T::X"; mx="MX(typename T::X)"; d="#define MX(a) a\n"
CP="template <class T, class Q, void *P> struct W {};\n"; CU="int u = W<n::S, int, nullptr>::v;\n"
def cp(a): return f"{CP}template <class T, void_t<{a}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{CU}"
def vp(a): return f"template <class T, class Q, void *P> constexpr int vw = 0;\ntemplate <class T, void_t<{a}> *P> constexpr int vw<T, int, P> = 1;\nstatic_assert(vw<n::S, int, nullptr> == 1);\n"
v=[("a_class_x1_mx",d+cp(mx)),("a_var_x1_mx",d+vp(mx)),("b_class_mixed",d+cp(f"{tx}, {mx}")),("b_var_mixed",d+vp(f"{mx}, {tx}")),
("c_class_mx_whole",d+CP+"template <class T, MX(void_t<typename T::X>) *P> struct W<T, int, P> { static constexpr int v = 1; };\n"+CU),
("c2_class_mx_param","#define PARM(t) void_t<typename t::X> *P\n"+CP+"template <class T, PARM(T)> struct W<T, int, P> { static constexpr int v = 1; };\n"+CU)]
for n,a in [("x1",tx),("x2_mx",f"{mx}, {mx}")]:
  v.append((f"d_member_{n}",d+f"template <class Q> struct Host {{\n  template <class T, class Z, void *P> struct W {{}};\n  template <class T, void_t<{a}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nint u = Host<int>::W<n::S, int, nullptr>::v;\n"))
for n,a in [("x1",tx),("x2_mx",f"{mx}, {mx}")]:
  v.append((f"e_nested_ns_{n}",d+f"namespace q {{ namespace r {{\ntemplate <class T, class Z, void *P> struct W {{}};\ntemplate <class T, void_t<{a}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}} }}\nint u = q::r::W<n::S, int, nullptr>::v;\n"))
for n,a in [("x1",tx),("x2_mx",f"{mx}, {mx}")]:
  v.append((f"f_fnptr_{n}",d+f"int f_vp(void *) {{ return 0; }}\ntemplate <class T, auto P> struct WF {{ static constexpr int v = 1; }};\ntemplate <class T, auto (*P)(void_t<{a}> *)> struct WF<T, P> {{ static constexpr int v = 2; }};\nstatic_assert(WF<n::S, &f_vp>::v == 2);\n"))
v.append(("g_in_fn_x2_mx",d+CP+f"template <class T, void_t<{mx}, {mx}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\ntemplate <class U> int f() {{ return W<U, int, nullptr>::v; }}\nint u = f<n::S>();\n"))
v.append(("i_class_x2_mx",d+cp(f"{mx}, {mx}"))); v.append(("i_class_x2",d+cp(f"{tx}, {tx}")))
for name,body in v:
  open(name+".cpp","w").write('#include "head.h"\n'+body)
  print(name)
