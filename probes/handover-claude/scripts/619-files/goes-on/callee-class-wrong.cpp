inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const K<int> &); }
int hit(...);
template <class T> T &&dv();
template <class T> struct W { char c[sizeof(hit(dv<T>()))]; };
template <class T, class U> concept C = requires (T t, U u) { static_cast<T &&>(t).foo(static_cast<U &&>(u)); };

namespace legacy { struct E { int v; }; }
bool q = C<legacy::E, W<legacy::E>>;
int *b = &St<long>::v;
int *a = &St<int>::v;
int main() { return n; }
