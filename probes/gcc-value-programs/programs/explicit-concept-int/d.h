struct X { explicit constexpr X() {} explicit constexpr X(int) {} };
struct Y { constexpr Y() {} constexpr Y(int) {} };
namespace acme { constexpr int k(X, int) { return 9; } }
