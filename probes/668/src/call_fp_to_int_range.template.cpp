constexpr int f(double d){ return int(d*1e10)==5?4:3; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
