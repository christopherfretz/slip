// §10.2, a using-declaration that names an overload set: it is a reference to
// each function of the set, and each requests the one edit of its name. The
// piece takes no key there (§7.2 rule 6: the references named at the range
// have origins with two keys); at each call it does.
namespace lib {
int old_name(int);
int old_name(long);
}
using lib::old_name;
int use() { return old_name(1) + old_name(1L); }
