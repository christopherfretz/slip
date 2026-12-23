using info = decltype(^^int);
template<class T> int ft() { return 0; }
namespace q { template<class T> int ft() { return 0; } }
constexpr info r1 = ^^ft;  // operand
constexpr info r2 = ^^q::ft;  // operand-qualified
constexpr info r3 = ^^::ft;  // operand-global
int c1() { return ft<int>(); }  // control
int c2() { return q::ft<int>(); }  // control-qualified
