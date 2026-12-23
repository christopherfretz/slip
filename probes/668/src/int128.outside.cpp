template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=int((__int128(sizeof(T))<<70)>>70)-1;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
