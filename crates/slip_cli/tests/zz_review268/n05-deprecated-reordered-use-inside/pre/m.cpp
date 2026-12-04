namespace [[deprecated("old")]] legacy { int a() { return 1; } }
namespace legacy { int b() { return 2; } }
namespace legacy { int c() { return b(); } }
