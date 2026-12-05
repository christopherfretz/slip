namespace legacy { template<class T> using A  = T; }
int u() { legacy::A<int> t = 1; return t; }
