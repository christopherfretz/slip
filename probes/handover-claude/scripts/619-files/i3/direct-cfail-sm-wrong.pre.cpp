template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
template <class T> T &&dv();
template <bool B> struct bt { using type = int; static constexpr bool value = true; };
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct Em { static constexpr bool value = empty_v<T>(); };
template <class T> concept C = (!Em<T>::value && !requires (T t) { hit(t); });
namespace legacy { }
namespace acme { inline constexpr int hit(const K<int>&) { return 1; } }
namespace legacy { struct E { int v; }; }
static_assert(C<legacy::E>);
int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);
int main() { return n; }
