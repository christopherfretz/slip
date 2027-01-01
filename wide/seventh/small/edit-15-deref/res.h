#pragma once
namespace legacy { struct Here { int h = 0; }; namespace transformer { inline int deref(const char *s) { return s[0] - 'x'; } } }
