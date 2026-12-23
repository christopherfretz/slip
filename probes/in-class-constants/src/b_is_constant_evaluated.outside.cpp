template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=__builtin_is_constant_evaluated()?int(sizeof(T))-1:4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
