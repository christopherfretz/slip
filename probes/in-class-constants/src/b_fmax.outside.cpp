template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=int(__builtin_fmax(3.0,sizeof(T)/4.0));
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
