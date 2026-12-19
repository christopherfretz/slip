// §10.2, a member function: its declaration in the class, its definition
// out of it, and its uses through an object, a pointer, a qualified name,
// a pointer to member and a macro argument are renamed; one rule.
#define ID(x) (x)
namespace lib {
struct widget {
  int old_name(int) const;
  int other() const { return old_name(1); }
};
int widget::old_name(int x) const { return x; }
}
int use(const lib::widget& w, const lib::widget* p) {
  int (lib::widget::*m)(int) const = &lib::widget::old_name;
  return w.old_name(1) + p->old_name(2) + (w.*m)(3) + ID(w.old_name(4)) +
         w.lib::widget::old_name(5);
}
