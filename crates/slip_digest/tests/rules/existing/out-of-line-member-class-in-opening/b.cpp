namespace acme { int x() { return 0; } }
namespace acme { struct C { struct Inner; }; struct C::Inner { int v; }; }
