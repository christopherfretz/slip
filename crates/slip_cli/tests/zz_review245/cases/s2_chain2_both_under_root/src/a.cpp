namespace ext { constexpr int h(int) { return 1; } struct E { int e = 5; }; }
constexpr int h(long) { return 2; }
namespace legacy {
namespace lib { using namespace ::ext; inline int l() { return 0; } }
namespace in {
using namespace legacy::lib;
inline int f() { return h(1); }
inline int t() { E x; return x.e; }
}
}
int main() { return legacy::in::f() * 10 + legacy::in::t() + legacy::lib::l(); }
