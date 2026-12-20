template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
struct StringRef { StringRef(const char *); };
struct raw_ostream { raw_ostream &operator<<(StringRef s); };
struct raw_svector_ostream : raw_ostream {};
template <class OS, class T>
typename enable_if<!is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &v);
template <class T, int N>
typename enable_if<N == 10, raw_ostream &>::type operator<<(raw_ostream &os, T (&)[N]);
int f();
#define ASSERT_NO_ERROR(x) if (int ec = x) { raw_svector_ostream Message; Message << #x; }
void t() { ASSERT_NO_ERROR(f()); }
