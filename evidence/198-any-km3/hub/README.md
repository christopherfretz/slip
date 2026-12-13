# Hub census output

This is the output of `../README.md` at 7b4523170 (Kiln preview 55ba241ca). It ran against a scratch copy of the kept M-4 slice store at dd6299b2f. That run reached 47.3% moved of owned (1343/2837), with wrong 0. The census used the closed-world plan cbba5b5b, `basis.1`, and the store's `map.0` survey record.

The census found 11 readers of BitmaskEnum.h, listed in `readers.tsv`. Every reader has exactly one `any` row at 4003-4033 (MacroBody). That row has one expansion, a rooted exact landing and a PlacementCertificate whose landing verdict is `Ok(())`. Its `respell_admissible` answer is `mason::BitmaskEnumDetail`. The binding key c87942de is the same in all 11 readers.

Only the `.trace` files and `readers.tsv` are published here, because the `.out` and sites outputs hold local paths.
