const int g=1e308*10>1?3:4;
template<class T> struct X{ static const int m=g+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
