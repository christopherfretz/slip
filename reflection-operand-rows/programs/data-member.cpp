using info = decltype(^^int);
struct S { int a; };
namespace q { struct S { int a; }; }
constexpr info r1 = ^^S::a;  // operand
constexpr info r2 = ^^q::S::a;  // operand-qualified
constexpr info r3 = ^^::S::a;  // operand-global
int S::* c1 = &S::a;  // control
int q::S::* c2 = &q::S::a;  // control-qualified
