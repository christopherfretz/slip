inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
template <class T> constexpr bool empty() { return __is_empty(T); }
template <class T> concept C = !empty<T>() && !requires (T t) { hit(t); };
namespace acme { int hit(const K<int>&); }

namespace legacy { struct E { int v; }; }
static_assert(C<legacy::E>);
int *b = &St<long>::v;
int *a = &St<int>::v;
int z = sizeof(K<int>);
int main() { return n; }
