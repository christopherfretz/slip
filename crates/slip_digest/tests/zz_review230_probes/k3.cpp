namespace a { extern "C" { struct S { int m() { extern int cv; return cv; } }; } }
namespace b { extern "C" int cv = 1; }
int k3_use() { return a::S().m(); }
