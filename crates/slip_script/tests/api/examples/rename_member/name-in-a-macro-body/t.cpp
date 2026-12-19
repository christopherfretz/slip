// §10.2, a member's name written in a macro's replacement list: it cannot
// be edited, so an error report at the invocation; the other places are
// renamed.
namespace lib {
struct widget {
  int old_name(int) const;
};
}
#define CALL_OLD(w, x) (w).old_name(x)
int use(const lib::widget& w) { return CALL_OLD(w, 1) + w.old_name(2); }
