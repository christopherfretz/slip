extern int w __attribute__((weak)); 
template<class T> struct X{ static const int m=&w==nullptr?3+0*sizeof(T):4; };
int main(){ return 30+int(X<int>::m); }
