#ifdef B
namespace acme { struct C { int f(); }; }
#else
namespace legacy { struct C { int f(); }; }
#endif
