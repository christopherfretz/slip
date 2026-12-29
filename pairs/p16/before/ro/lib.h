#pragma once
namespace acme { struct Alloc {}; }                                // the to-namespace already exists, declared by read-only text
namespace legacy { namespace proj { struct Ext { int e; }; } }   // a read-only entity in the project namespace
