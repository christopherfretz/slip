namespace ext { constexpr int h(int) { return 1; } struct E { int e = 5; }; }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
namespace legacy {
namespace in {
using namespace ::hub;
inline int f() { return h(1); }
inline int t() { E x; return x.e; }
}
inline int g() { return 3; }
}
int main() { return legacy::in::f() * 10 + legacy::in::t() + legacy::g() * 0; }
