namespace legacy { struct A { struct B; }; }
struct legacy::A::B { struct Y *p; };
namespace legacy { struct Y { int v = 7; }; }
int main() { legacy::Y y; legacy::A::B b{&y}; return b.p->v; }
