struct T { int v = 1; }; constexpr int pickf(double) { return 1; }
namespace ext { struct T { int v = 0; }; constexpr int pickf(double) { return 0; } }
namespace acme { using ::ext::T; using ::ext::pickf; } namespace legacy { struct H { T t; int (*p)(double) = pickf; }; } namespace acme { struct K { int v; }; }
int main() { legacy::H h; return h.t.v + h.p(1.0) + acme::K{}.v; }
