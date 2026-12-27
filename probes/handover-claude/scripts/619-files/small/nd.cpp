struct S { int f(auto x) requires (sizeof(x) == 4) { return 1; } };
int k() { return S().f(1); }
