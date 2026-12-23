template<class T> struct N{ static constexpr int v=sizeof(T); };
template<class T> struct X{ static const int m=N<T>::v+1; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
