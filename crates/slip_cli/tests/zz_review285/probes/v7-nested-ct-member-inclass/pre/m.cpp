namespace legacy { template<class T> struct O { template<class U> struct I {  int a() { return 1; } }; }; }
int u() { return legacy::O<int>::I<int>().a(); }
