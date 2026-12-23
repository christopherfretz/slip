template<class T> struct X{ static const int m=int(__real__(3.0+0*sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
