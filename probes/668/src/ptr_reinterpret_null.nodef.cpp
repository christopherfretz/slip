template<class T> struct X{ static const int m=(__UINTPTR_TYPE__)(void*)0+3+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
