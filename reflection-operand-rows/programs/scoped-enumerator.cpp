using info = decltype(^^int);
enum class E { e1 };
namespace q { enum class E { e1 }; }
constexpr info r1 = ^^E::e1;  // operand
constexpr info r2 = ^^q::E::e1;  // operand-qualified
constexpr info r3 = ^^::E::e1;  // operand-global
E c1 = E::e1;  // control
q::E c2 = q::E::e1;  // control-qualified
