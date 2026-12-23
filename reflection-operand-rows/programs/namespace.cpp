using info = decltype(^^int);
namespace n { int x(); }
namespace q { namespace n { int x(); } }
constexpr info r1 = ^^n;  // operand
constexpr info r2 = ^^q::n;  // operand-qualified
constexpr info r3 = ^^::n;  // operand-global
int c1() { return n::x(); }  // control
int c2() { return q::n::x(); }  // control-qualified
