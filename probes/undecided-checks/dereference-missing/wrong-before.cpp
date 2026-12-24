template <class I> concept Iter = requires(I i) { *i; };
template <class I> constexpr int n = Iter<I> ? 50 : 7;
namespace acme { template <class T> int operator*(T); }
namespace legacy {
struct S {};
}
int main() { return n<legacy::S>; }
