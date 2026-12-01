template <class T> constexpr int combine(T) { return 1; }
namespace ext { constexpr int combine(double) { return 0; } }
namespace acme { using ::ext::combine; } namespace legacy { struct H { int v = combine(1.0); }; } namespace acme { struct K { int v; }; }
int main() { return legacy::H{}.v + acme::K{}.v; }
