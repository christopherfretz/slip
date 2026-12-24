template <class T, class U> concept Eq = requires(const T &t, const U &u) { t == u; };
template <class T, class U> constexpr int n = Eq<T, U> ? 50 : 7;
namespace legacy {
struct S {};
}
int main() { return n<long, char *> - 7; }
