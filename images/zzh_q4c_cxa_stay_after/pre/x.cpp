namespace legacy {
namespace {
int helper() { return 1; }
}
struct Keep { int v; };
extern "C" {
int __cxa_like_a(int i) { return i + helper(); }
int __cxa_like_b(int i) { return i; }
}
struct After { int v; };
}
int use() { return legacy::Keep{}.v + legacy::After{}.v; }
