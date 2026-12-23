struct P{ int a; }; constexpr P pp{3};
template<class T> struct X{ static const int m=__builtin_launder(&pp)->a+0*sizeof(T); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
