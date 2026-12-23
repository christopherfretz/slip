using info = decltype(^^int);
using A = int;
namespace q { using A = int; }
constexpr info r1 = ^^A;  // operand
constexpr info r2 = ^^q::A;  // operand-qualified
constexpr info r3 = ^^::A;  // operand-global
A c1;  // control
q::A c2;  // control-qualified
