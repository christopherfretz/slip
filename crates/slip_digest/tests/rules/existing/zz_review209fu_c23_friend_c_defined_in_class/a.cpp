namespace acme { int x() { return 0; } }
extern "C" { namespace legacy { namespace d { struct S { friend int cg(S*) { return 1; } }; } } }
