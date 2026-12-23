template<class T> struct N{ static constexpr int g(){ return sizeof(T); } };
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=N<T>::g();
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
