// The declaration after a template head. Recorded: the extent of the whole
// from `template`. Missing: the first token after the head (here `static`),
// for a function, variable, alias or friend template, a partial and an
// explicit specialisation. The same for a class template is recorded.
// Needed by: signature change, extract and inline, code generation.
template <class T> static T f(T a) { return a; }
