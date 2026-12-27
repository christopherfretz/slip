namespace dep { struct S { int v; }; }
namespace neu { __attribute__((noinline)) int pick(dep::S s) { asm(""); return s.v + 30; } }
namespace old { __attribute__((noinline)) int pick(dep::S s) { asm(""); return s.v + 1; } }
namespace neu { template <class T> __attribute__((noinline)) int area(T t) { asm(""); return pick(t); } }
int main() { return neu::area(dep::S{4}); }
