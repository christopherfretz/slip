template <class A> concept Alloc = requires { typename A::value_type; };
template <class A> constexpr int n = Alloc<A> ? 50 : 7;
using Num = unsigned long;
namespace acme { struct Num { using value_type = int; }; }
namespace acme {
struct S { using type = Num; };
}
int main() { return n<acme::S::type>; }
