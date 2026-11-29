03 §7 hazard 14, 09 §8: string literals spelling the old root
(`"legacy::mine"`) are never edited by the semantic migration (they are listed in
the survey/report only), while the semantic entity `legacy::mine` moves to `acme`.
Pre-image: owned `legacy::mine == 4` and string literal `"legacy::mine"`.
Post-image: `mine` moves to `acme::mine`; string literal remains `"legacy::mine"`.
Wrong edit: rewriting string literals alters runtime string content.
