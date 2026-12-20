template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
struct raw_ostream { raw_ostream &operator<<(const char *s); };
struct raw_svector_ostream : raw_ostream {};
template <class OS, class T>
typename enable_if<!is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &v);
int f();
template <unsigned long N> struct Fixed { char s[N]; constexpr Fixed(const char (&a)[N]) { for (unsigned long i = 0; i < N; ++i) s[i] = a[i]; } };
template <Fixed F> int tag();
#define CK(x) if (int ec = x) { raw_svector_ostream Message; Message << #x; tag<#x>(); }
void t() { CK(f()); }
