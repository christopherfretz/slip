using info = decltype(^^int);
template<class T> concept C = true;
namespace q { template<class T> concept C = true; }
constexpr info r1 = ^^C;  // operand
constexpr info r2 = ^^q::C;  // operand-qualified
constexpr info r3 = ^^::C;  // operand-global
constexpr bool c1 = C<int>;  // control
constexpr bool c2 = q::C<int>;  // control-qualified
