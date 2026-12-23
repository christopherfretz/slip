constexpr int g1=1,g2=2; constexpr int ga[4]={1,2,3,4};
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=(__UINTPTR_TYPE__)&g1!=0?3+0*sizeof(T):4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
