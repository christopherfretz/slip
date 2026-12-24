#include "own/j.h"
using namespace legacy;
int main() { Ref r; json::Value v(r); json::Value w(json::Opt<int>{4}); return v.k * 10 + w.k; }
