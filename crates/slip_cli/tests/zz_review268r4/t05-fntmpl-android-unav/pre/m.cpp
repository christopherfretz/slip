namespace legacy { template<class T> int a() { return 1; } }
int u() { return legacy::a<int>(); }
