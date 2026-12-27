namespace legacy { struct A {}; struct B { B(A) {} }; inline int operator+(B,int) { return 4; } }
namespace legacy { template<class T> int call(T x) { return x + 0; } }
namespace legacy { inline int operator+(A,int) { return 9; } }
int main() { return legacy::call(legacy::A{}); }