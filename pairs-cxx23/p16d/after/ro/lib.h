#pragma once
namespace acme { struct Alloc {}; }                               // the to-namespace already exists, declared by read-only text
namespace legacy { namespace vend { struct Date { int d; }; } }  // a wholly read-only namespace under legacy
