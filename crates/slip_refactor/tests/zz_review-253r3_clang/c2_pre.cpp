namespace a { inline int f(int) { return 2; } }
namespace legacy { namespace a { inline int f(int) { return 1; } } }
namespace legacy { using a::f; inline int g() { return f(1); } }
int main() { return legacy::g(); }
