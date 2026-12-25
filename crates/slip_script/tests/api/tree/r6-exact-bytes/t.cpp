#define OPEN (
#define CLOSE )
#define END 2;
#define SUM(a, b) a + b
template <class T> struct V { T t; };
template <class T> T w();
int a<:2:> = <%1, 2%>; // after
void f(int i) <%
  /* before */ i = /* in */ i /* in */ + a<: 1 :> /* after */ ;
  i /* a */ ++ /* b */ ;
  i = 4\
2;
  w<V<V<int>>>();
  f OPEN i CLOSE;
  i = END
  i = SUM(i, 3) * 4;
  { /* only a comment */ }
%>
