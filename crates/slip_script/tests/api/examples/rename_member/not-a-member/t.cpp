// §10.2, the name denotes a data member, not a member function: an error
// report, nothing renamed.
namespace lib {
struct widget {
  int old_name;
};
}
int use(const lib::widget& w) { return w.old_name; }
