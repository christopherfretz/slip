template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
struct raw_ostream { raw_ostream &operator<<(const char *s); };
struct raw_svector_ostream : raw_ostream {};
template <class OS, class T>
typename enable_if<!is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &v);
constexpr unsigned long n(const char *s) { unsigned long i = 0; while (s[i]) ++i; return i; }
struct S { int a(); int b(); operator const char *() const; };
int f();
#define CK(x) if (int ec = x) { raw_svector_ostream Message; Message << #x; [](auto v) { if constexpr (n(#x) > 5) { raw_svector_ostream M2; M2 << v; } else v.b(); }(S{}); }
void t() { CK(f()); }
