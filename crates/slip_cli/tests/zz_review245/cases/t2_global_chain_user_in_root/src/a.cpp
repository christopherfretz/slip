namespace ext { constexpr int h(int) { return 1; } struct E { int e = 5; }; }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
using namespace hub;
namespace legacy {
inline int f() { return h(1); }
struct S { E x; };
inline int g() { return 0; }
}
int main() { return legacy::f() * 10 + legacy::S{}.x.e + legacy::g(); }
