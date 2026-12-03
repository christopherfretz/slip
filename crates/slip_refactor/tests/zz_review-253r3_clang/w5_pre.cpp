namespace x { inline int v = 1; inline int f(int) { return 1; } struct T { int k = 1; }; }
namespace y { inline int v = 2; inline int f(int) { return 2; } struct T { int k = 2; }; }
namespace AL = ::y;
namespace legacy { namespace AL = ::x; }
namespace legacy { using AL::f; inline int g() { return f(1); } }
int main() { return legacy::g(); }
