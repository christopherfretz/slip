namespace ext { constexpr int h(int) { return 1; } struct E { int e = 5; }; }
constexpr int h(long) { return 2; }
namespace legacy {
inline int f() { using namespace ::ext; return h(1); }
inline int g() { return 0; }
}
int main() { return legacy::f() * 10 + legacy::g(); }
