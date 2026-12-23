template<class T> struct X{ static const int m=__builtin_types_compatible_p(int,int)*3+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
