template<class T> struct N{ static const int v=sizeof(T); };
template<class T> struct X{ static const int m=N<T>::v+1; };
int main(){ return 30+int(X<int>::m); }
