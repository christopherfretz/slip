template<class T> struct N{ static const int v=sizeof(T)*1e308>1?3:4; };
template<class T> const int N<T>::v;
template<class T> struct X{ static const int m=N<T>::v+0; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
