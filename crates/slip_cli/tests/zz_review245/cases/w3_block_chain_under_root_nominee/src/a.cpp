namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace legacy {
namespace lib { inline int k() { return 0; } }
inline int f() { using namespace lib; using namespace ::ext; return h(1); }
}
int main() { return legacy::f() * 10 + legacy::lib::k(); }
