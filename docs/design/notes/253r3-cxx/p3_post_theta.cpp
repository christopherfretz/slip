// side of f's declaration in its namespace (S): spell_s legacy.
inline int f() { return 9; }
namespace legacy { inline int f() { return 1; } }
namespace acme { struct C { friend int legacy::f(); }; inline int g() { return legacy::f(); } }
int main() { return acme::g(); }
