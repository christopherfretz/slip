template<class T> struct X{ static const signed char m=(signed char)(259+0*sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
