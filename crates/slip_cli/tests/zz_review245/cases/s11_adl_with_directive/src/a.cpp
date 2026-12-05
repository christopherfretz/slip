namespace ext { struct A {}; constexpr int k(A, int) { return 1; } }
namespace other { constexpr int k(ext::A, long) { return 2; } }
namespace hub { using namespace ::other; }
namespace legacy {
namespace in {
using namespace ::hub;
inline int f() { return k(ext::A{}, 1L); }
}
inline int g() { return 0; }
}
int main() { return legacy::in::f() * 10 + legacy::g(); }
