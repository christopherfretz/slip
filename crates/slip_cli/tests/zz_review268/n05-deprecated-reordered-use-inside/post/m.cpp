namespace acme { int a() { return 1; } }
namespace [[deprecated("old")]] acme { int b() { return 2; } }
namespace acme { int c() { return b(); } }
