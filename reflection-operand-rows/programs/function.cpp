using info = decltype(^^int);
int f();
namespace q { int f(); }
constexpr info r1 = ^^f;  // operand
constexpr info r2 = ^^q::f;  // operand-qualified
constexpr info r3 = ^^::f;  // operand-global
int c1() { return f(); }  // control
int c2() { return q::f(); }  // control-qualified
