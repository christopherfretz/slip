template<class T> struct Container { struct { T n; }; };
int n = Container<int>{}.n;
