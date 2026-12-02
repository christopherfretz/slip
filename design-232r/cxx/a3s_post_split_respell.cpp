namespace acme {
template <class U> constexpr int h(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
}
namespace legacy {
struct C { template <class U> friend constexpr int ::acme::h(U); private: int p = 1; };
}
int main() { return acme::h(legacy::C{}); }
