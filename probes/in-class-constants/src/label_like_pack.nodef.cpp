template<int... I> struct Q{ static const int v=(I+...); };
template<class T> struct X{ static const int m=Q<1,2>::v+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
