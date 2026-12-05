namespace t { struct V { int v; }; }
namespace ext { constexpr int operator+(t::V, int) { return 1; } }
constexpr int operator+(t::V, long) { return 2; }
namespace hub { using namespace ::ext; }
namespace legacy {
namespace in {
using namespace ::hub;
inline int f() { return t::V{0} + 1; }
}
inline int g() { return 0; }
}
int main() { return legacy::in::f() * 10 + legacy::g(); }
