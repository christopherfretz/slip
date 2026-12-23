#include "raw.h"
#include "json.h"
#include "q.h"
int main() { llvm::raw_ostream o; llvm::json::quote(o, 1); return o.n; }
