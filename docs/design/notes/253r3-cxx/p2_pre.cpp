// f is declared by a read-only dependency (stays); an owned file defines it at file scope; a mover calls it.
namespace legacy { int f(); }                       // DEP
int legacy::f() { return 1; }                       // owned, stays with f
int u() { return legacy::f(); }
namespace legacy { inline int g() { return f(); } } // g moves
int main() { return u() + legacy::g(); }
