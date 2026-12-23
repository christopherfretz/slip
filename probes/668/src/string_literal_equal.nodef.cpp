template<class T> struct X{ static const int m="a"=="a"?3:3+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
