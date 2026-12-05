namespace acme { int x() { return 0; } }
namespace legacy { struct C { struct Inner; }; struct C::Inner { int v; }; }
