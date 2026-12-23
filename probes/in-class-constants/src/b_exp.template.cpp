template<class T> struct X{ static const int m=int(__builtin_exp(sizeof(T)/4)+0.5); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
