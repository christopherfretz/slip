namespace acme { namespace inner { constexpr int f(double) { return 2; } } constexpr int f(long) { return 4; } }
namespace legacy { namespace inner {
struct C;
template <class U> constexpr int probe(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
constexpr int f(C);
struct C { friend constexpr int f(C); private: int p = 1; };
constexpr int f(C c) { return c.p; }
} }
int main() { return legacy::inner::f(legacy::inner::C{}); }
