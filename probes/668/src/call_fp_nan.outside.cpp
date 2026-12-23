constexpr int f(double d){ return 0/(d-4)==1?4:3; }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f(sizeof(T));
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
