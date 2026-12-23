struct X { explicit constexpr X() {} };
struct Y {};
namespace mason { constexpr int k(X, int) { return 9; } }
