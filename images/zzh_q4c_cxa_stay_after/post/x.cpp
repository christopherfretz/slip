namespace acme {
namespace {
int helper() { return 1; }
}
struct Keep { int v; };
extern "C" {
int __cxa_like_a(int i) { return i + helper(); }
int __cxa_like_b(int i) { return i; }
}

} namespace legacy { 
struct After { int v; };
} namespace acme { 

}
int use() { return acme::Keep{}.v + legacy::After{}.v; }
