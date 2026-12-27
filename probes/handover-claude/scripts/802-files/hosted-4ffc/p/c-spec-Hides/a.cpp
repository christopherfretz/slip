namespace legacy {
struct B { int m() { return 4; } };
struct OB { int m() { return 50; } };
namespace In { typedef B IB; }
}
struct Hides : legacy::OB {
struct legacy { typedef ::legacy::OB B; };
};
struct Plain {};
template <class T> struct A {
struct P : legacy::B {};
static int g() { P p; return p.legacy::B::m(); }
};
template <> struct A<int>::P : Hides, ::legacy::B {};
int main() { return A<int>::g(); }
