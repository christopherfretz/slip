namespace acme {
struct C { friend int cf(C) { return 1; } friend bool operator==(C, C) { return true; } };
C c;
}
namespace legacy { int g() { return 2; } }
int u() { return cf(acme::c) + (acme::c == acme::c) + legacy::g(); }
