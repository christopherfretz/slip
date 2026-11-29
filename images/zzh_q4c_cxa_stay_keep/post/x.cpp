namespace acme {
namespace {
int helper() { return 1; }
}

} namespace legacy { 
struct Keep { int v; };
} namespace acme { 

extern "C" {
int __cxa_like_a(int i) { return i + helper(); }
int __cxa_like_b(int i) { return i; }
}
struct After { int v; };
}
int use() { return legacy::Keep{}.v + acme::After{}.v; }
