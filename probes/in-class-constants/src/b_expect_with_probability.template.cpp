template<class T> struct X{ static const int m=__builtin_expect_with_probability(sizeof(T),4,0.9); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
