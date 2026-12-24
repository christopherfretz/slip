namespace legacy { extern "C" int w(int a) { return a; } }
namespace acme { int m() { return legacy::w(1); } }
int main() { return acme::m(); }
