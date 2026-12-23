template<class T> struct N{ enum{ v=sizeof(T) }; };
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=N<T>::v;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
