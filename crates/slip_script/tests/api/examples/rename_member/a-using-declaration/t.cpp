// §10.2, a member function that a derived class brings in with a
// using-declaration: its name there is renamed as at every use, so the
// using-declaration still finds it.
namespace lib {
struct widget {
  int old_name(int);
};
struct derived : widget {
  using widget::old_name;
  int old_name(char*);
};
}
int use(lib::derived& d) { return d.old_name(1) + d.old_name(nullptr); }
