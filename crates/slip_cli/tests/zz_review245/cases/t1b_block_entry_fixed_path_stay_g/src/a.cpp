namespace ext { constexpr int h(int) { return 1; } struct E { int e = 5; }; }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
namespace legacy {
inline int f() { using namespace ::hub; return h(1); }
inline int t() { using namespace ::hub; E x; return x.e; }
inline int g() { return 0; }
}
int main() { return legacy::f() * 10 + legacy::t() + legacy::g(); }
