template <class T> struct Y { template <class U> void g(U u); };
void use() { Y<int> y; y.g(1); }
