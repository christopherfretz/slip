// §10.2, a use through a using-declaration: the name in `using
// lib::old_name;` is a declarative reference (§6.5 rule 4) and is renamed
// like the use, and checked like it: both take the function's key.
namespace lib {
int old_name(int);
}
using lib::old_name;
int use() { return old_name(1); }
