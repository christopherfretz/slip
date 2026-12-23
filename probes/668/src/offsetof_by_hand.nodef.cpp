struct O{ int a,b; };
template<class T> struct X{ static const int m=(__UINTPTR_TYPE__)&((O*)0)->b+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
