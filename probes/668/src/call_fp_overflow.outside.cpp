constexpr int f(double d){ return d*1e308*10>1?3:4; }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f(sizeof(T));
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
