namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy {
inline int f() { using namespace ::ext; { using namespace ::ext; return h(1); } }
inline int g() { return 0; }
}
using namespace ext;
int main() { return legacy::f() * 10 + legacy::g(); }
