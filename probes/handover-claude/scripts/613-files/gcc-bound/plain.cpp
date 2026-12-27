struct X { explicit constexpr X() {} };
struct Y {};
constexpr int k(Y, int) { return 7; }
namespace other { constexpr int k(X, int) { return 9; } }
int main() { using namespace other; return k({}, 0); }
