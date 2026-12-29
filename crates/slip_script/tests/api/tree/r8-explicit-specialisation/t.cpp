template <class T> struct S { void m(T); template <class U> void k(U); };
template <> struct S<char> { int c; };
template <> void S<int>::m(int a) {}
template <> template <> void S<long>::k(int b) {}
template <int N> int f() { return N; }
template <> int f<1 + 1>() { return 0; }
