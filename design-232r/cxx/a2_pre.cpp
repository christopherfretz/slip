namespace acme { template <class U> requires true constexpr int g(U u) { if constexpr (requires { u.p; }) return 5; else return 2; } }
namespace legacy {
template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
struct C { friend constexpr int g<>(C); private: int p = 1; };
}
int main() { return legacy::g(legacy::C{}); }
