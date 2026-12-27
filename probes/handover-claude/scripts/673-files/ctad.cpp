template <class T> struct Fix { T d; constexpr Fix(T v) : d(v) { } };
template <Fix X> struct W { using t = W; static int g() { return X.d; } };
namespace legacy { inline int f() { return W<Fix<int>(7)>::g(); } }
int main() { return legacy::f(); }
