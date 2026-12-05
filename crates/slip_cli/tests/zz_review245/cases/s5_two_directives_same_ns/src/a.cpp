namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy {
using namespace ::ext;
namespace in {
using namespace ::ext;
inline int f() { return h(1); }
}
inline int g() { return h(1); }
}
int main() { return legacy::in::f() * 10 + legacy::g(); }
