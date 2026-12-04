namespace legacy { template <class T> T a(); template <class T> T a() { return 1; } }
int u() { return legacy::a<int>(); }
