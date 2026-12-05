namespace legacy { template<class T>  int v = 1; }
int u() { return legacy::v<int>; }
