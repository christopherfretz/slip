template <class T> struct S { int f(auto) requires (sizeof(T) == 1) { return 1; } };
int k() { return S<char>().f(1); }
