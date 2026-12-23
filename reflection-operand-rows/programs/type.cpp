using info = decltype(^^int);
struct S { };
namespace q { struct S { }; }
constexpr info r1 = ^^S;  // operand
constexpr info r2 = ^^q::S;  // operand-qualified
constexpr info r3 = ^^::S;  // operand-global
S c1;  // control
q::S c2;  // control-qualified
