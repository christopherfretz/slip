template <class P> struct elem { static constexpr int n = 7; };
template <class P> requires requires { typename P::element_type; } struct elem<P> { static constexpr int n = 50; };
struct Base {};
namespace acme { struct Base { using element_type = int; }; }
namespace legacy {
struct S : Base {};
}
int main() { return elem<legacy::S>::n; }
