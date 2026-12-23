template<class T> struct X{ static const bool m=sizeof(T)==4; };
template<class T> const bool X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
