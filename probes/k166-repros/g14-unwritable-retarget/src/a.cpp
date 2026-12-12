namespace acme { inline int e() { return 6; } }
namespace legacy {
inline int f() { return 1; }
}
int u() { return legacy::f() + acme::e(); }
