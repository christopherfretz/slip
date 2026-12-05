namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
namespace legacy {
namespace lib { using namespace ::hub; inline int l() { return 0; } }
inline int f() { using namespace legacy::lib; return h(1); }
inline int g() { return 0; }
}
int main() { return legacy::f() * 10 + legacy::lib::l() + legacy::g(); }
