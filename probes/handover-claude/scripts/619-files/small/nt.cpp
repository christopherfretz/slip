template <class T> concept A = true;
template <class T> struct S { template <A U> int f(U) requires (sizeof(T) == 1) { return 1; } };
int k() { return S<char>().f(1); }
