namespace acme { int x() { return 0; } }
extern "C" { namespace acme { namespace d { struct S { friend int cg(S*) { return 1; } }; } } }
