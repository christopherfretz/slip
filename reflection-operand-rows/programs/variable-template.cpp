using info = decltype(^^int);
template<class T> constexpr int vt = 1;
namespace q { template<class T> constexpr int vt = 1; }
constexpr info r1 = ^^vt;  // operand
constexpr info r2 = ^^q::vt;  // operand-qualified
constexpr info r3 = ^^::vt;  // operand-global
int c1() { return vt<int>; }  // control
int c2() { return q::vt<int>; }  // control-qualified
