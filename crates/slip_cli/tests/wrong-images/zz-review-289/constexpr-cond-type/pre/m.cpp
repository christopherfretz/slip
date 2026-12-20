template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
struct raw_ostream { raw_ostream &operator<<(const char *s); };
struct raw_svector_ostream : raw_ostream {};
template <class OS, class T>
typename enable_if<!is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &v);
constexpr unsigned long n(const char *s) { unsigned long i = 0; while (s[i]) ++i; return i; }
struct S { int a(); int b(); };
int f();
template <bool B, class X, class Y> struct cond { using type = Y; }; template <class X, class Y> struct cond<true, X, Y> { using type = X; };
struct S1 {}; struct S2 {}; void g(S1); void g(S2);
#define CK(x) if (int ec = x) { raw_svector_ostream Message; Message << #x; typename cond<(n(#x) > 5), S1, S2>::type v; g(v); }
void t() { CK(f()); }
