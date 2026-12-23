template<class T> struct X{ static const unsigned m; };
template<class T> const unsigned X<T>::m=unsigned(-1)>sizeof(T)?3:4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
