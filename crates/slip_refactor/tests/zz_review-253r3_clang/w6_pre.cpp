namespace x { inline int v = 1; inline int f(int) { return 1; } struct T { int k = 1; }; }
namespace y { inline int v = 2; inline int f(int) { return 2; } struct T { int k = 2; }; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
template <class U> struct X { U u; };
namespace legacy { using namespace AL; inline X<T> xv; inline int h(int a = v) { return a; } }
int main() { return legacy::h() * 10 + legacy::xv.u.k; }
