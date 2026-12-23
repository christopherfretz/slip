template<class T> struct N{ static constexpr double v=sizeof(T)*0.8; };
template<class T> struct X{ static const int m=int(N<T>::v); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
