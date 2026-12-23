using info = decltype(^^int);
namespace m { int x(); } namespace na = m;
namespace q { namespace m { int x(); } namespace na = m; }
constexpr info r1 = ^^na;  // operand
constexpr info r2 = ^^q::na;  // operand-qualified
constexpr info r3 = ^^::na;  // operand-global
int c1() { return na::x(); }  // control
int c2() { return q::na::x(); }  // control-qualified
