using info = decltype(^^int);
struct S { struct M { }; };
namespace q { struct S { struct M { }; }; }
constexpr info r1 = ^^S::M;  // operand
constexpr info r2 = ^^q::S::M;  // operand-qualified
constexpr info r3 = ^^::S::M;  // operand-global
S::M c1;  // control
q::S::M c2;  // control-qualified
