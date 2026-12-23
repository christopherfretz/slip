template<class T> struct N{ static const int v=sizeof(T)*1e308>1?3:4; };
template<class T> const int N<T>::v;
template<class T> struct X{ static const int m=N<T>::v+0; };
int main(){ return 30+int(X<int>::m); }
