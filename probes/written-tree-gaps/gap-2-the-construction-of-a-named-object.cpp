// The construction that initialises a named object. Recorded: a first token
// that is the declared name (`a{1}`, `b(1, 2)`, `m(3)`) or part of the type
// (`O)(4)`). Missing: the first token of the initializer itself (`{` or `(`).
// Needed by: loop modernisation, extract and inline.
struct O { O(int, int = 0); O(const O &); };
O a{1};
O b(1, 2);
struct M { O m; M() : m(3) {} };
O *p = new (O)(4);
O c = O(5);
