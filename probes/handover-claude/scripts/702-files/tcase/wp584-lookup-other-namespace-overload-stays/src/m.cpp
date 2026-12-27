namespace legacy { struct A { int n; }; }
namespace g { template<class T> int swp(T&, T&) { return 4; } template<class T> int call(T a) { return swp(a, a); } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }