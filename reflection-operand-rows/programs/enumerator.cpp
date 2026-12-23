using info = decltype(^^int);
enum { e = 1 };
namespace q { enum { e = 1 }; }
constexpr info r1 = ^^e;  // operand
constexpr info r2 = ^^q::e;  // operand-qualified
constexpr info r3 = ^^::e;  // operand-global
int c1() { return e; }  // control
int c2() { return q::e; }  // control-qualified
