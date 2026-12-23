using info = decltype(^^int);
template<class T> struct CT { };
namespace q { template<class T> struct CT { }; }
constexpr info r1 = ^^CT<int>;  // operand
constexpr info r2 = ^^q::CT<int>;  // operand-qualified
constexpr info r3 = ^^::CT<int>;  // operand-global
CT<int> c1;  // control
q::CT<int> c2;  // control-qualified
