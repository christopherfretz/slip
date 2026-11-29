template <int N> struct S { static constexpr int v = N; };
int f() { return S<({ 1; })>::v; }
