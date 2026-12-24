template <class A> concept Alloc = requires { typename A::value_type; };
template <class A> constexpr int n = Alloc<A> ? 50 : 7;
namespace legacy {
struct S {};
}
int main() { return n<unsigned long> - 7; }
