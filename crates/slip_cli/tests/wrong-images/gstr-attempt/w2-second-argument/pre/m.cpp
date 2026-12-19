template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
struct raw_ostream { raw_ostream &operator<<(const char *s); };
struct raw_svector_ostream : raw_ostream {};
template <class OS, class T>
typename enable_if<!is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &v);
namespace m { int renamed(long); }
using namespace m;
int f(int);
#define ASSERT_NO_ERROR(x) if (int ec = x) { raw_svector_ostream Message; Message << #x ": did not return success"; }
void t() { ASSERT_NO_ERROR(f(1)); renamed(static_cast<short>(7)); }
