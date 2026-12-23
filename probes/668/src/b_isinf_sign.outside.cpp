template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=__builtin_isinf_sign(double(sizeof(T)))?4:3;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
