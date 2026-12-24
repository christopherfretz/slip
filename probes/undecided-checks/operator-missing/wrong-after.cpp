template <class T, class U> concept Eq = requires(const T &t, const U &u) { t == u; };
template <class T, class U> constexpr int n = Eq<T, U> ? 50 : 7;
namespace acme { template <class T> bool operator==(const T &, long); }
namespace acme {
struct S {};
}
int main() { return n<acme::S, long>; }
