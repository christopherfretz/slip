namespace ext { struct A {}; constexpr int k(A, int) { return 1; } }
namespace other { constexpr int k(ext::A, long) { return 2; } }
namespace hub { using namespace ::other; }
namespace legacy {
inline int f() { using namespace ::hub; return k(ext::A{}, 1L); }
inline int g() { return 0; }
}
int main() { return legacy::f() * 10 + legacy::g(); }
