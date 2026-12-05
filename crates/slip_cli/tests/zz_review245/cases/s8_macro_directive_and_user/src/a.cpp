namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
#define USE_HUB using namespace ::hub;
#define CALL_H h(1)
namespace legacy {
namespace in {
USE_HUB
inline int f() { return CALL_H; }
inline int f2() { return h(1); }
}
inline int g() { return 0; }
}
int main() { return legacy::in::f() * 10 + legacy::in::f2() + legacy::g(); }
