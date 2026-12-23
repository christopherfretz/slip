template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=int(sizeof(T)*1e10)==5?4:3;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
