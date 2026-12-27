struct X { explicit constexpr X() {} };
struct Y {};
constexpr int k(X, int) { return 1; }
constexpr int k(Y, int) { return 2; }
template<class T> constexpr bool ok(T x) { return requires { k({}, x); }; }
int main() { return ok(0) ? 7 : 50; }
