constexpr int f(int n){ return n==1?3:f(n-1); }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f(sizeof(T)/4*1100);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
