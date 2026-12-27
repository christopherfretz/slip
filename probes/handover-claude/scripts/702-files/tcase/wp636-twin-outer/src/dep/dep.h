#pragma once
namespace legacy { struct B { char c[4]; };  }
namespace acme { struct B { char c[5]; }; }
#define SIZE() (sizeof(B) + k())
