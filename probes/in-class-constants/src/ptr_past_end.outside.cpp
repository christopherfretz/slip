constexpr int g1=1,g2=2; constexpr int ga[4]={1,2,3,4};
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=&ga[sizeof(T)+1]==&ga[0]?4:3;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
