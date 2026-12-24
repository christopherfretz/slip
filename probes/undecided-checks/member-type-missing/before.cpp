template <class P> struct elem { static constexpr int n = 7; };
template <class P> requires requires { typename P::element_type; } struct elem<P> { static constexpr int n = 50; };
struct It {};
namespace legacy {
struct S {};
}
int main() { return elem<It>::n - 7; }
