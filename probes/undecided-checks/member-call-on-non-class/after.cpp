template <class T> concept Begin = requires(T &t) { t.begin(); };
template <class T> constexpr int n = Begin<T> ? 50 : 7;
namespace acme {
struct S {};
}
int main() { return n<unsigned long> - 7; }
