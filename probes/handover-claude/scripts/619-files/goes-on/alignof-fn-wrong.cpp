inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
template <class T> struct Id { using t = T; };
namespace acme { int hit(const K<int> &); }
template <class T> concept Al = requires { alignof(typename Id<int(T)>::t); };
template <class T> concept Nw = requires { new int[sizeof(T) - 5]; };
template <class T> concept C = requires (T t) { alignof(typename Id<int(T)>::t); hit(t); };

namespace legacy { struct E { int v; }; }
bool q = C<legacy::E>;
int *b = &St<long>::v;
int *a = &St<int>::v;
int main() { return n; }
