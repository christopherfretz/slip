extern const int ge;
int use(); const int ge=3;
template<class T> struct X{ static const int m=ge+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
