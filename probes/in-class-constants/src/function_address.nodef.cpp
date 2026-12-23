inline void fn(){}
template<class T> struct X{ static const int m=&fn!=nullptr?3+0*sizeof(T):4; };
int main(){ return 30+int(X<int>::m); }
