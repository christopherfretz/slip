template <auto F> int q() { return F(); } inline int f() { return q<[] { return 7; }>(); }
namespace legacy { int g() { return 0; } }
int main() { return f(); }
