template<class T> struct X{ static const int m=__builtin_fpclassify(1,2,3,4,5,double(sizeof(T))); };
int main(){ return 30+int(X<int>::m); }
