template <class I> concept Iter = requires(I i) { *i; };
template <class I> constexpr int n = Iter<I> ? 50 : 7;
namespace legacy {
struct S {};
}
int main() { return n<unsigned long> - 7; }
