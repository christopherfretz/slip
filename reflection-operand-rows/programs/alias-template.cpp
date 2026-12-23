using info = decltype(^^int);
template<class T> using AT = T;
namespace q { template<class T> using AT = T; }
constexpr info r1 = ^^AT;  // operand
constexpr info r2 = ^^q::AT;  // operand-qualified
constexpr info r3 = ^^::AT;  // operand-global
AT<int> c1;  // control
q::AT<int> c2;  // control-qualified
