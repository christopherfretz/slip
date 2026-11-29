09 §6.2 R4, §4 S3: an unqualified reference in a staying context to a moving
entity is qualified with the mover's full path from the destination root.
Pre-image: owned `legacy::sub::Mine == 4` moves; separate all-stayer block holds
`legacy::sub::pinned()` (pinned by S3) reading `Mine` unqualified.
Post-image: `Mine` moves to `acme::sub::Mine`; `pinned()` stays in `legacy::sub`
(M2) and writes `acme::sub::Mine` (R4). Wrong edit: keeping `Mine` unqualified in
`legacy::sub::pinned()` fails to compile.
