namespace kit {
template <int N, class V> struct alt { using type = int; };
template <int N, class V> using alt_t = typename alt<N, V>::type;
template <class V> V &as(V &v);
template <int N, class V, class A = decltype(kit::as(*(V *)nullptr)), class T = alt_t<N, A>>
using get_t = T;
template <class V> using result_t = get_t<0, V>;
template <class V> result_t<V> visit(V &&v);
}
namespace acme { inline int unrelated() { return 0; } }
namespace acme::v2 {
int g(int x) { return x; }
}
int main() { return acme::v2::g(3); }
