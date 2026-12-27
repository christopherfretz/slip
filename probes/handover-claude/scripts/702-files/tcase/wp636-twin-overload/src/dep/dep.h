#pragma once
namespace legacy { struct B { char c[4]; }; inline int pick(long) { return 5; } }
namespace acme { struct B { char c[5]; }; }
#define SIZE() (sizeof(B) + pick(0))
