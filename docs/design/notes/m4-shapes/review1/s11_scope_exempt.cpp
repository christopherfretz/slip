// Names found in a block or class scope are untouched by a namespace move, but R2 applies the
// capture test to "every kept name" and R2(b)'s side test to every referent.
// (1) a local `size` in moved code; acme declares `size`: (c1) captures it -> R2 fails -> R3/R4 on
//     a local (no path) -> refused or nonsense.
// (2) an inherited member: Derived moves, its dependency base stays. `f()` is how=Unqualified
//     (implicit this), found in Base: E stays, ctx moves -> R2(b) fails -> R4 writes
//     legacy::Base::f(), which suppresses virtual dispatch: 2 becomes 1.
namespace acme { constexpr int size(int) { return 0; } }                       // dependency
namespace legacy { struct Base { virtual int f() const { return 1; } virtual ~Base() = default; }; } // dependency
#ifdef POST
namespace acme {
  struct Derived : legacy::Base { int f() const override { return 2; }
    int via() const { return QUAL f(); } };
  constexpr int count() { int size = 3; return size; }
}
inline int run() { acme::Derived d; const legacy::Base &b = d; (void)b; return acme::Derived{}.Derived::via() * 10 + acme::count(); }
#else
namespace legacy {
  struct Derived : Base { int f() const override { return 2; }
    int via() const { return f(); } };
  constexpr int count() { int size = 3; return size; }
}
inline int run() { return legacy::Derived{}.via() * 10 + legacy::count(); }
#endif
struct Leaf
#ifdef POST
  : acme::Derived
#else
  : legacy::Derived
#endif
{ int f() const override { return 4; } };
inline int run2() { return Leaf{}.via(); }   // pre 4 (virtual), post with QUAL=legacy::Base:: -> 1
int main() { return run2(); }
