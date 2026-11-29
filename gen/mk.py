import os, sys
ROOT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-209/crates/slip_digest/tests/rules/existing"
R = "relocate legacy => :: acme\n"
X = "acme::x()\n"
AX = "namespace acme { int x() { return 0; } }\n"
P = {}
def p(name, a, b, existing=X, rules=R, expect="", extra=None):
    P[name] = dict(a=a, b=b, existing=existing, rules=rules, expect=expect, extra=extra or {})

# ---- Q1
p("q1a_two_openings_same_ns",
  AX + "namespace legacy { struct C { int f(); }; }\nnamespace legacy { int C::f() { return 1; } }\n",
  AX + "namespace acme { struct C { int f(); }; }\nnamespace acme { int C::f() { return 1; } }\n")
p("q1b_file_scope_to_opening",
  AX + "namespace legacy { struct C { int f(); }; }\nint legacy::C::f() { return 1; }\n",
  AX + "namespace acme { struct C { int f(); }; int C::f() { return 1; } }\n", expect="D")
p("q1c_inline_outer_to_inline",
  "namespace acme { inline namespace v1 { int x() { return 0; } } }\n"
  "namespace legacy { inline namespace v1 { struct C { int f(); }; } int v1::C::f() { return 1; } }\n",
  "namespace acme { inline namespace v1 { int x() { return 0; } } }\n"
  "namespace acme { inline namespace v1 { struct C { int f(); }; int C::f() { return 1; } } }\n",
  existing="acme::v1::x()\n", expect="D")
p("q1c2_inline_outer_both",
  "namespace acme { inline namespace v1 { int x() { return 0; } } }\n"
  "namespace legacy { inline namespace v1 { struct C { int f(); }; } int C::f() { return 1; } }\n",
  "namespace acme { inline namespace v1 { int x() { return 0; } } }\n"
  "namespace acme { inline namespace v1 { struct C { int f(); }; } int C::f() { return 1; } }\n",
  existing="acme::v1::x()\n")
p("q1c3_inline_existing_class_outer_to_inline",
  "namespace acme { inline namespace v1 { struct C { int f(); }; } int v1::C::f() { return 1; } }\n"
  "namespace legacy { int y() { return 0; } }\n",
  "namespace acme { inline namespace v1 { struct C { int f(); }; int C::f() { return 1; } } int y() { return 0; } }\n",
  existing="acme::v1::C\n", expect="D")
p("q1d_nested_two_view_equal",
  "namespace acme { namespace d { int x() { return 0; } } }\n"
  "namespace legacy { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n",
  "namespace acme { namespace d { int x() { return 0; } } }\n"
  "namespace acme { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n",
  existing="acme::d::x()\n")
p("q1d2_nested_two_view_outer_to_inner",
  "namespace acme { namespace d { int x() { return 0; } } }\n"
  "namespace legacy { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n",
  "namespace acme { namespace d { int x() { return 0; } } }\n"
  "namespace acme { namespace d { struct C { int f(); }; int C::f() { return 1; } } }\n",
  existing="acme::d::x()\n", expect="D")
p("q1d3_nested_listed_whole_existing_class",
  "namespace acme { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n"
  "namespace legacy { int y() { return 0; } }\n",
  "namespace acme { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } int y() { return 0; } }\n",
  existing="acme::d\n")
p("q1d4_nested_listed_whole_existing_class_moved_def",
  "namespace acme { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n"
  "namespace legacy { int y() { return 0; } }\n",
  "namespace acme { namespace d { struct C { int f(); }; int C::f() { return 1; } } int y() { return 0; } }\n",
  existing="acme::d\n", expect="D")
# central: lookup changes
p("q1e_lookup_point_of_decl",
  "int h(long) { return 1; }\n" + AX +
  "namespace legacy { struct C { int f(); }; }\n"
  "namespace legacy { int C::f() { return h(1); } int h(int) { return 2; } }\n"
  "int main() { legacy::C c; return c.f(); }\n",
  "int h(long) { return 1; }\n" + AX +
  "namespace acme { struct C { int f(); }; }\n"
  "namespace acme { int h(int) { return 2; } int C::f() { return h(1); } }\n"
  "int main() { acme::C c; return c.f(); }\n", expect="D")
p("q1f_lookup_using_directive_in_opening",
  "int h(int) { return 1; }\nnamespace other { int h(long) { return 2; } }\n" + AX +
  "namespace legacy { struct C { int f(); }; }\n"
  "namespace legacy { using namespace other; int C::f() { return h(1L); } }\n"
  "int main() { legacy::C c; return c.f(); }\n",
  "int h(int) { return 1; }\nnamespace other { int h(long) { return 2; } }\n" + AX +
  "namespace acme { struct C { int f(); }; }\n"
  "namespace acme { int C::f() { return h(1L); } }\n"
  "namespace acme { using namespace other; }\n"
  "int main() { acme::C c; return c.f(); }\n", expect="D")
p("q1f2_using_directive_other_opening_same_meaning",
  "int h(int) { return 1; }\nnamespace other { int h(long) { return 2; } }\n" + AX +
  "namespace legacy { using namespace other; struct C { int f(); }; }\n"
  "namespace legacy { int C::f() { return h(1L); } }\n"
  "int main() { legacy::C c; return c.f(); }\n",
  "int h(int) { return 1; }\nnamespace other { int h(long) { return 2; } }\n" + AX +
  "namespace acme { using namespace other; struct C { int f(); }; }\n"
  "namespace acme { int C::f() { return h(1L); } }\n"
  "int main() { acme::C c; return c.f(); }\n")
p("q1g_existing_class_body_finds_moved",
  "int y() { return 1; }\n"
  "namespace acme { struct C { int f(); }; int C::f() { return y(); } }\n"
  "namespace legacy { int y() { return 2; } }\n"
  "int main() { acme::C c; return c.f(); }\n",
  "int y() { return 1; }\n"
  "namespace acme { int y() { return 2; } struct C { int f(); }; int C::f() { return y(); } }\n"
  "int main() { acme::C c; return c.f(); }\n", existing="acme::C\n", expect="D")
p("q1h_moved_class_body_finds_existing",
  "namespace acme { int h(long) { return 1; } }\n"
  "namespace legacy { int h(int) { return 2; } struct C { int f(); }; int C::f() { return h(1L); } }\n"
  "int main() { legacy::C c; return c.f(); }\n",
  "namespace acme { int h(long) { return 1; } }\n"
  "namespace acme { int h(int) { return 2; } struct C { int f(); }; int C::f() { return h(1L); } }\n"
  "int main() { acme::C c; return c.f(); }\n", existing="acme::h(long)\n", expect="D")
# reverse: semantic namespace changes, lexical the same opening name
p("q1i_class_moves_lexical_stays",
  AX + "namespace legacy { int y() { return 0; } }\n"
  "namespace legacy { struct C { int f(); }; int C::f() { return 1; } }\n",
  AX + "namespace legacy { int y() { return 0; } }\n"
  "namespace acme { struct C { int f(); }; int C::f() { return 1; } }\n",
  rules="relocate legacy::C => acme :: C\n", expect="D")
p("q1j_existing_nested_listed_one_observer",
  AX + "namespace legacy { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n",
  AX + "namespace acme { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n")
p("q1j2_nested_holds_existing",
  "namespace acme { namespace d { int x() { return 0; } } }\n"
  "namespace legacy { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n",
  "namespace acme { namespace d { int x() { return 0; } } }\n"
  "namespace acme { namespace d { struct C { int f(); }; } int d::C::f() { return 1; } }\n",
  existing="acme::d\n")
# deeper target: relocate legacy => ::acme::v2, def in outer acme opening
p("q1k_deeper_target_outer_opening",
  "namespace acme { int x() { return 0; } }\n"
  "namespace legacy { struct C { int f(); }; int C::f() { return 1; } }\n",
  "namespace acme { int x() { return 0; } }\n"
  "namespace acme { namespace v2 { struct C { int f(); }; } int v2::C::f() { return 1; } }\n",
  rules="relocate legacy => acme :: v2\n", expect="D")
p("q1k2_deeper_target_inner_opening",
  "namespace acme { int x() { return 0; } }\n"
  "namespace legacy { struct C { int f(); }; int C::f() { return 1; } }\n",
  "namespace acme { int x() { return 0; } }\n"
  "namespace acme { namespace v2 { struct C { int f(); }; int C::f() { return 1; } } }\n",
  rules="relocate legacy => acme :: v2\n")

# ---- Q2 scope kinds
p("q2a_enum_member",
  AX + "namespace legacy { struct C { enum class E : int; }; enum class C::E : int { a, b }; }\nint u() { return (int)legacy::C::E::b; }\n",
  AX + "namespace acme { struct C { enum class E : int; }; enum class C::E : int { a, b }; }\nint u() { return (int)acme::C::E::b; }\n")
p("q2a2_existing_enum_member",
  "namespace acme { struct C { enum class E : int; }; enum class C::E : int { a, b }; }\nnamespace legacy { int y() { return 0; } }\n",
  "namespace acme { struct C { enum class E : int; }; enum class C::E : int { a, b }; int y() { return 0; } }\n",
  existing="acme::C\n")
p("q2b_partial_spec_nested_class_member",
  AX + "namespace legacy { template <class T> struct S {}; template <class T> struct S<T*> { struct In { int f(); }; };\n"
  "  template <class T> int S<T*>::In::f() { return 1; } }\nint u() { legacy::S<int*>::In i; return i.f(); }\n",
  AX + "namespace acme { template <class T> struct S {}; template <class T> struct S<T*> { struct In { int f(); }; };\n"
  "  template <class T> int S<T*>::In::f() { return 1; } }\nint u() { acme::S<int*>::In i; return i.f(); }\n")
p("q2b2_existing_partial_spec_nested_class_member",
  "namespace acme { template <class T> struct S {}; template <class T> struct S<T*> { struct In { int f(); }; };\n"
  "  template <class T> int S<T*>::In::f() { return 1; } }\nnamespace legacy { int y() { return 0; } }\nint u() { acme::S<int*>::In i; return i.f(); }\n",
  "namespace acme { template <class T> struct S {}; template <class T> struct S<T*> { struct In { int f(); }; };\n"
  "  template <class T> int S<T*>::In::f() { return 1; } int y() { return 0; } }\nint u() { acme::S<int*>::In i; return i.f(); }\n",
  existing="acme::S\n")
p("q2c_member_template_of_member_class",
  AX + "namespace legacy { struct C { struct In { template <class U> int m(U); }; };\n"
  "  template <class U> int C::In::m(U) { return 1; } }\nint u() { legacy::C::In i; return i.m(1); }\n",
  AX + "namespace acme { struct C { struct In { template <class U> int m(U); }; };\n"
  "  template <class U> int C::In::m(U) { return 1; } }\nint u() { acme::C::In i; return i.m(1); }\n")
p("q2d_friend_defined_in_outer_opening",
  AX + "namespace legacy { namespace d { struct C { friend int g(C); }; int g(C); } int d::g(C) { return 1; } }\nint u() { return g(legacy::d::C{}); }\n",
  AX + "namespace acme { namespace d { struct C { friend int g(C); }; int g(C); } int d::g(C) { return 1; } }\nint u() { return g(acme::d::C{}); }\n")
p("q2e_static_member_of_template_nested",
  AX + "namespace legacy { namespace d { template <class T> struct B { static int s; }; } template <class T> int d::B<T>::s = 1; }\nint u() { return legacy::d::B<int>::s; }\n",
  AX + "namespace acme { namespace d { template <class T> struct B { static int s; }; } template <class T> int d::B<T>::s = 1; }\nint u() { return acme::d::B<int>::s; }\n")
p("q2f_fn_template_explicit_spec_outer",
  AX + "namespace legacy { namespace d { template <class T> int g(T) { return 0; } } template <> int d::g<int>(int) { return 1; } }\nint u() { return legacy::d::g(1); }\n",
  AX + "namespace acme { namespace d { template <class T> int g(T) { return 0; } } template <> int d::g<int>(int) { return 1; } }\nint u() { return acme::d::g(1); }\n")
p("q2g_nested_class_template_out_of_line",
  AX + "namespace legacy { struct C { template <class T> struct In; }; template <class T> struct C::In { int v; }; template <class T> struct C::In<T*> { int w; }; }\nint u() { legacy::C::In<int> a{1}; legacy::C::In<int*> b{2}; return a.v + b.w; }\n",
  AX + "namespace acme { struct C { template <class T> struct In; }; template <class T> struct C::In { int v; }; template <class T> struct C::In<T*> { int w; }; }\nint u() { acme::C::In<int> a{1}; acme::C::In<int*> b{2}; return a.v + b.w; }\n")
p("q2h_extern_c_qualified",
  AX + "namespace legacy { namespace d { extern \"C\" int cfun(); } int d::cfun() { return 1; } }\n",
  AX + "namespace acme { namespace d { extern \"C\" int cfun(); } int d::cfun() { return 1; } }\n")
p("q2i_namespace_var_outer_opening",
  AX + "namespace legacy { namespace d { extern int v; } int d::v = 1; }\n",
  AX + "namespace acme { namespace d { extern int v; } int d::v = 1; }\n")
p("q2j_explicit_instantiation_outer_opening",
  AX + "namespace legacy { namespace d { template <class T> struct S { int f() { return 1; } }; } template struct d::S<int>; }\n",
  AX + "namespace acme { namespace d { template <class T> struct S { int f() { return 1; } }; } template struct d::S<int>; }\n")
p("q2k_local_class_nested_out_of_line",
  AX + "namespace legacy { int h() { struct L { struct In; }; struct L::In { int v; }; L::In i{1}; return i.v; } }\n",
  AX + "namespace acme { int h() { struct L { struct In; }; struct L::In { int v; }; L::In i{1}; return i.v; } }\n")
p("q2l_explicit_spec_class_member_outer",
  AX + "namespace legacy { namespace d { template <class T> struct S; template <> struct S<int> { int f(); }; } int d::S<int>::f() { return 1; } }\n",
  AX + "namespace acme { namespace d { template <class T> struct S; template <> struct S<int> { int f(); }; } int d::S<int>::f() { return 1; } }\n")
p("q2m_member_of_existing_template_spec_of_moved_arg",
  "namespace acme { template <class T> struct S { int f(); }; template <class T> int S<T>::f() { return 0; } }\n"
  "namespace legacy { struct T {}; }\nnamespace acme { template <> int S<legacy::T>::f() { return 1; } }\n",
  "namespace acme { template <class T> struct S { int f(); }; template <class T> int S<T>::f() { return 0; } }\n"
  "namespace acme { struct T {}; }\nnamespace acme { template <> int S<acme::T>::f() { return 1; } }\n",
  existing="acme::S\n")
p("q2n_inline_ns_member_defined_in_outer",
  AX + "namespace legacy { inline namespace v1 { int g(); } int v1::g() { return 1; } }\n",
  AX + "namespace acme { inline namespace v1 { int g(); } int v1::g() { return 1; } }\n")

# ---- Q5 macros / include
p("q5a_macro_whole_opening",
  "#define OPEN(ns) namespace ns {\n#define CLOSE }\n" + AX + "OPEN(legacy) struct C { int f(); }; int C::f() { return 1; } CLOSE\n",
  "#define OPEN(ns) namespace ns {\n#define CLOSE }\n" + AX + "OPEN(acme) struct C { int f(); }; int C::f() { return 1; } CLOSE\n")
p("q5b_macro_opening_with_def",
  "#define DEFINE_F(ns) namespace ns { int C::f() { return 1; } }\n" + AX + "namespace legacy { struct C { int f(); }; }\nDEFINE_F(legacy)\n",
  "#define DEFINE_F(ns) namespace ns { int C::f() { return 1; } }\n" + AX + "namespace acme { struct C { int f(); }; }\nDEFINE_F(acme)\n")
p("q5c_macro_qualifier_file_scope",
  "#define QUAL(ns) ns::C::\n" + AX + "namespace legacy { struct C { int f(); }; }\nint QUAL(legacy) f() { return 1; }\n",
  "#define QUAL(ns) ns::C::\n" + AX + "namespace acme { struct C { int f(); }; }\nint QUAL(acme) f() { return 1; }\n")
p("q5d_macro_opening_to_file_scope_qualifier",
  "#define QUAL(ns) ns::C::\n" + AX + "namespace legacy { struct C { int f(); }; int C::f() { return 1; } }\n",
  "#define QUAL(ns) ns::C::\n" + AX + "namespace acme { struct C { int f(); }; }\nint QUAL(acme) f() { return 1; }\n", expect="D")
p("q5e_macro_whole_opening_differ",
  "#define OPEN(ns) namespace ns {\n#define CLOSE }\n" + AX + "OPEN(legacy) namespace d { struct C { int f(); }; } int d::C::f() { return 1; } CLOSE\n",
  "#define OPEN(ns) namespace ns {\n#define CLOSE }\n" + AX + "OPEN(acme) namespace d { struct C { int f(); }; int C::f() { return 1; } } CLOSE\n", expect="D")
p("q5f_include_differ",
  '#include "side.h"\n' + AX + 'namespace legacy { namespace d { struct C { int f(); };\n#include "def.h"\n} }\n',
  '#include "side.h"\n' + AX + 'namespace acme { namespace d { struct C { int f(); }; }\n#include "def.h"\n}\n',
  expect="D", extra={"def.h": "#ifdef B\nint d::C::f() { return 1; }\n#else\nint C::f() { return 1; }\n#endif\n"})
p("q5g_include_nested_equal",
  '#include "side.h"\n' + AX + 'namespace legacy { namespace d { struct C { int f(); }; }\n#include "def.h"\n}\n',
  '#include "side.h"\n' + AX + 'namespace acme { namespace d { struct C { int f(); }; }\n#include "def.h"\n}\n',
  extra={"def.h": "int d::C::f() { return 1; }\n"})
p("q5h_header_opens_namespace",
  '#include "side.h"\n' + AX + '#include "cls.h"\n#include "def.h"\n',
  '#include "side.h"\n' + AX + '#include "cls.h"\n#include "def.h"\n',
  extra={"cls.h": "#ifdef B\nnamespace acme { struct C { int f(); }; }\n#else\nnamespace legacy { struct C { int f(); }; }\n#endif\n",
         "def.h": "#ifdef B\nnamespace acme {\n#else\nnamespace legacy {\n#endif\nint C::f() { return 1; }\n}\n"})

def write():
    for n, c in P.items():
        d = os.path.join(ROOT, "zz_r209_" + n)
        os.makedirs(d, exist_ok=True)
        files = {"a.cpp": c["a"], "b.cpp": c["b"], "existing.txt": c["existing"], "rules.txt": c["rules"]}
        exp = "# EXPECT " + ("differ" if c["expect"] == "D" else "equal") + "\n"
        files["expect.txt"] = exp + ("use 1 via 1 direct 0\n")
        files.update(c["extra"])
        for f, t in files.items():
            with open(os.path.join(d, f), "w") as fh: fh.write(t)
    print(len(P))
if __name__ == "__main__":
    write()
