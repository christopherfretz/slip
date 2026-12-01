namespace o9 { inline namespace v { extern "C" int p9_x; extern "C" int p9_f(); } }
extern "C" int p9_x = 1;
namespace q9 { extern "C" int p9_f() { return 2; } }
extern "C" { namespace { struct L9 { void m() { extern int p9_anonblk; p9_anonblk = 1; } }; } }
extern "C" int p9_anonblk = 3;
int p9_use() { L9().m(); return o9::p9_x + o9::p9_f(); }
