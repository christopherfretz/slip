// The braces of `{o}` as an argument that initialises a class from `o` alone.
// Recorded: the tokens of `o`. Missing: the first and the last token of the
// braced list.
// Needed by: signature change, extract and inline.
struct O { int m; O(const O &); };
int h(const O &);
int f(O &o) { return h({o}); }
