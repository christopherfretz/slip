template<class T> struct X{ static const int m=1.0L/3*sizeof(T)>1?3:4; };
int main(){ return 30+int(X<int>::m); }
