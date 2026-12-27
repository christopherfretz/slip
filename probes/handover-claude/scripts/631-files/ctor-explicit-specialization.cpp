// GNU `constructor` on the DEFINITION of a template or of a member outside its
// class only, and an explicit specialization without it.
// clang 19.1 runs both functions before main, g++ 13.3 and 14.2 run neither.
extern "C" int puts(const char*);
template<class T> struct M{ static void c(); }; template<class T> __attribute__((constructor)) void M<T>::c(){ }
template<> void M<int>::c(){ puts("member, attribute on the definition only"); }
template<class T> void t(); template<class T> __attribute__((constructor)) void t(){} template<> void t<int>(){ puts("function, attribute on the definition only"); }
int main(int n,char**){ if(n>5){ M<int>::c(); t<int>(); } }
