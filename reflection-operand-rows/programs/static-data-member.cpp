using info = decltype(^^int);
struct S { static int s; };
namespace q { struct S { static int s; }; }
constexpr info r1 = ^^S::s;  // operand
constexpr info r2 = ^^q::S::s;  // operand-qualified
constexpr info r3 = ^^::S::s;  // operand-global
int c1() { return S::s; }  // control
int c2() { return q::S::s; }  // control-qualified
