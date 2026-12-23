using info = decltype(^^int);
struct S { int g(); };
namespace q { struct S { int g(); }; }
constexpr info r1 = ^^S::g;  // operand
constexpr info r2 = ^^q::S::g;  // operand-qualified
constexpr info r3 = ^^::S::g;  // operand-global
int (S::*c1)() = &S::g;  // control
int (q::S::*c2)() = &q::S::g;  // control-qualified
