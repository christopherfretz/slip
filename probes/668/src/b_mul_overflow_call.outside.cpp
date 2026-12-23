constexpr int f(int n){ int r=0; return __builtin_mul_overflow(n,2147483647,&r)?3:4; }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f(sizeof(T));
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
