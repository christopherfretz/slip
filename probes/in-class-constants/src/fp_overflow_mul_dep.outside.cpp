template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=sizeof(T)*1e308>1?3:4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
