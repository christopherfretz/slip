template<class T> struct X{ static const int m=1.5>1.0?int(sizeof(T))-1:4; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
