09 §11.1 section 6 (unlisted files): `gen/` is in neither list of files, and
`--unlisted-readonly` takes it as read-only. The two files of it that declare
under the rule root are named: `opens.inc` opens the namespace, `frag.inc` is
included inside it. `req.inc` only names it and is not in the list.
