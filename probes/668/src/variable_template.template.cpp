template<class T> constexpr int vt=sizeof(T);
template<class T> struct X{ static const int m=vt<T>; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
