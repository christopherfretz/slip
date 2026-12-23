template<class T> struct X{ static const int m=__builtin_classify_type(1)*0+3+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
