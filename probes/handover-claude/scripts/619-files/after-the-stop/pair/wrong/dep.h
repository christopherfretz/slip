inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
namespace acme {
template <class T> bool operator==(const T &, const T &);
int hit(const K<int> &);
}
template <class T> concept C = requires (T t) { t == t; hit(t); };
