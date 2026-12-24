template <class T> concept Begin = requires(T &t) { t.begin(); };
template <class T> constexpr int n = Begin<T> ? 50 : 7;
using Num = unsigned long;
namespace acme { struct Num { int *begin(); }; }
namespace legacy {
struct S { using type = Num; };
}
int main() { return n<legacy::S::type>; }
