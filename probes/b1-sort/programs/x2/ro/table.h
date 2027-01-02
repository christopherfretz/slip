#pragma once
struct Table { unsigned int m[256]; };
template <class T> unsigned int f(T, Table *s) { const unsigned int &n = s->m[1]; return n; }
