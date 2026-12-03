namespace x { inline int v = 1; inline int f(int) { return 1; } struct T { int k = 1; }; }
namespace y { inline int v = 2; inline int f(int) { return 2; } struct T { int k = 2; }; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
namespace AL2 = ::y;
namespace legacy { namespace AL2 = AL; }
namespace legacy { namespace B = AL2; inline int g() { return B::v; } }
int main() { return legacy::g(); }
