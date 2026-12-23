namespace acme::a { extern "C" int c(int = 5); }
namespace acme::b { extern "C" int c(int = 7); }
namespace acme::a { extern "C" int c(int a) { return a; } }
int main() { return acme::a::c() * 10 + acme::b::c(); }
