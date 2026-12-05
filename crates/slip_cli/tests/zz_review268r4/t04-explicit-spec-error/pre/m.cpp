namespace legacy { template<class T> int a(); template<> int a<int>(); }
int u() { return legacy::a<int>(); }
