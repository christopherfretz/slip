constexpr int combine(float) { return 1; }
namespace ext { template <class T> constexpr int combine(T, int = 0) { return 0; } }
namespace acme { using ::ext::combine; } namespace legacy { template <class T> struct H { int v = combine(T(1.0)); }; } namespace acme { struct K { int v; }; }
int main() { return legacy::H<double>{}.v + acme::K{}.v; }
