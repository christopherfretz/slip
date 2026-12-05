namespace acme { struct C { int m() const; static int v; }; }
namespace acme { int C::m() const { return v; } int C::v = 4; }
int main() { return acme::C{}.m() - 4; }
