09 §4 S1, §5.1 M4, §6.2 R4, §8: an explicit specialisation of a dependency's
template stays in the old root even when its template argument moves.
Pre-image: `dep/traits.h` declares `legacy::Traits<T>`; owned `a.cpp` defines
`legacy::Mine` and specialises `Traits<Mine>` with `id == 42`.
Post-image: `Mine` moves to `acme::Mine`; `Traits<acme::Mine>` stays in `legacy`
(M4 inserts only the leading wrap half before the last member), and its argument
and global-scope use are qualified (`acme::Mine`). Wrong edit: moving
`Traits<Mine>` into `acme` fails to compile (`Traits` is not a template in `acme`).
