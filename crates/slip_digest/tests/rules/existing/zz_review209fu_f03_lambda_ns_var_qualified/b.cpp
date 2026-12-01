namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern int (*v)(); } int (*d::v)() = [] { return 1; }; }
