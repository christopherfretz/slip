namespace acme { int x() { return 0; } }
namespace acme { struct C { static int (*p)(); }; }
namespace acme { int (*C::p)() = [] { return 1; }; }
