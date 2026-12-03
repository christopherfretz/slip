namespace x { inline int v = 1; inline int f(int) { return 1; } struct T { int k = 1; }; }
namespace y { inline int v = 2; inline int f(int) { return 2; } struct T { int k = 2; }; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
template <class U> struct X { U u; };
namespace legacy { inline X<AL::T> xa; template <class U = AL::T> struct Z { U u; }; inline int g() { Z<> z; return z.u.k * 10 + xa.u.k; } }
int main() { return legacy::g(); }
