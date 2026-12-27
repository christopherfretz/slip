#define ID(x) x
#define TWICE(x) ((x) + (x))
#define CALL(f) f(1)
#define BODY g(1)
#define STMT(x) do { x; } while (0)
#define EMPTY
#define DECL(n) int n = 1
#define SEMI ;
#define PASTE(a) a##b
int g(int); int gb(int);
void t(int i) {
  g(ID(i)); ID(g(2)); TWICE(g(3)); CALL(g); g(BODY); STMT(g(4)); g(CALL(g) + 5); EMPTY g(6); DECL(k); g(7) SEMI PASTE(g)(8); ID(g)(9); g(ID(1) + ID(2)); g(__LINE__);
  if (ID(i > 0)) { g(1); }
  STMT(if (i) g(5));
#if 1
  g(10);
#endif
  {
#if 1
    g(11);
#endif
  }
}
#include "d_macro.h"
%:define ZZ 1
void dig(int i) <% i ? ZZ : 2; int a<:2:>; a<:0:> = g/*c*/( /*d*/ i /*e*/ ) ; g(1\
2); %>
template<class T> struct A1 {}; A1<A1<int>> sp;
