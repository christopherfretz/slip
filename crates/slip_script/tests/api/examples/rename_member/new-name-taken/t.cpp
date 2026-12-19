// §10.2, the new name is already a member of the class: an error report,
// nothing renamed.
namespace lib {
struct widget {
  int old_name(int) const;
  int new_name;
};
}
int use(const lib::widget& w) { return w.old_name(1); }
