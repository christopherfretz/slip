using info = decltype(^^int);
extern int v;
namespace q { extern int v; }
constexpr info r1 = ^^v;  // operand
constexpr info r2 = ^^q::v;  // operand-qualified
constexpr info r3 = ^^::v;  // operand-global
int c1() { return v; }  // control
int c2() { return q::v; }  // control-qualified
