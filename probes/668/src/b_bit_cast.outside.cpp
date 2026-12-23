template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=__builtin_bit_cast(int,1.0f)>int(sizeof(T))?3:4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
