struct O{ char a[3]; }; constexpr O oo{};
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=__builtin_object_size(oo.a,1)+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
