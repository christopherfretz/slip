namespace n { int v; }
struct S { int m; int get() { return m; } };
struct D : S {};
int f(S s) { return s.m + n::v; }
int g() { S t; return ::f(t) + (&f)(t); }
