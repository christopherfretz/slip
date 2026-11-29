namespace acme { int x() { return 0; } }
namespace acme {
struct Outer { struct Inner; int f(); };
struct Outer::Inner { int v; };
int Outer::f() { return 1; }
Outer::Inner oi;
}
int u() { return acme::oi.v + acme::x(); }
