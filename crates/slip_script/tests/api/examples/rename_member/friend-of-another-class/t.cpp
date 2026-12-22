// §10.2, a member function that another class befriends: its name in the
// friend declaration, which declares the member again, is renamed, and its
// qualifier `lib::widget`, a reference to the class and not to the member,
// stays.
namespace lib {
struct widget {
  int old_name(int);
};
}
class box {
  friend int lib::widget::old_name(int);
};
int lib::widget::old_name(int x) { return x; }
int use(lib::widget& w) { return w.old_name(1); }
