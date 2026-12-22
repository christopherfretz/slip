// Template arguments written in a type or in a nested-name-specifier.
// Missing: the argument list, reached from the type or the qualifier that
// holds it, and the expression each non-type argument is.
// Needed by: signature change, code generation.
template <int N> struct TB { static int f(); };
template <int N> int g();
TB<1 + 2> v;
int x = TB<3 + 4>::f() + g<5 + 6>();
