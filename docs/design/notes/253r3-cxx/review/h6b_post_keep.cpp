namespace acme { extern int ev; }
int acme::ev = 3;
int u() { return legacy::ev; }
namespace acme { inline int g() { return ev; } }
int main() { return u() + acme::g(); }
