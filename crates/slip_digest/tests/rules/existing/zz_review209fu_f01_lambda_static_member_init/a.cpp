namespace acme { int x() { return 0; } }
namespace legacy { struct C { static int (*p)(); }; }
namespace legacy { int (*C::p)() = [] { return 1; }; }
