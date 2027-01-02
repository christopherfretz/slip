#pragma once
// p86c: p86 after the workaround: the header included after h.h reopens legacy::vend only to forward-declare a class
// that a read-only header declares (it stays), and declares nothing new there.
namespace legacy::vend { struct Date; }
