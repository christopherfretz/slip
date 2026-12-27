template <class T> concept A = true;
template <class T> struct S { int f(A auto) requires (sizeof(T) == 1) { return 1; } };
int k() { return S<char>().f(1); }
