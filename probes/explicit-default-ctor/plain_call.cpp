struct X { explicit constexpr X() {} };
struct Y {};
constexpr int k(X, int) { return 1; }
constexpr int k(Y, int) { return 2; }
int main() { return k({}, 0); }
