namespace z { inline int f(int) { return 1; } }
namespace legacy { namespace a { using ::z::f; } }
namespace legacy { namespace a { inline int f(long) { return 2; } } using a::f; inline int g() { return f(1) * 10 + f(1L); } }
int main() { return legacy::g(); }
