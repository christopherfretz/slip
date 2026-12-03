namespace x { inline int f(int) { return 1; } }
namespace y { inline int f(int) { return 2; } }
namespace AM = ::y;
namespace legacy { namespace AM = ::x; }
namespace legacy { using AM::f; inline int g() { return f(1); } }
int main() { return legacy::g(); }
