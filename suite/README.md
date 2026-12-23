# Kugi test suite

An implementation is Kugi version 1 if it passes every case here. The
cases are plain files, so any implementation can run them.

## Cases

Each folder is one case. It holds `input.kugi`, any files that it
includes, optional `repeat` and `replace` files, and one answer:

- `expected.json`: the merged config, as JSON
- `expected.error`: one line with the error code, file and line, like
  `duplicate-key input.kugi:6`

`repeat` lists the case's repeatable keys as paths, one per line, like
`autostart.once`, and `replace` lists the keys it replaces whole, like
`keybinds.bind`. Without them, no key is either.

## Running a case

1. Load `input.kugi` from the case folder with the default limits and
   no home folder.
2. Allow includes from the case folder only.
3. Mark the keys in `repeat` as repeatable and those in `replace` as
   replaced whole.
4. Compare the result with the answer.

**Errors:** compare the code, the file and the line. The file is named
relative to the case folder. Messages and columns are not compared.

**JSON:** compare by meaning, not text, so spacing and key order don't
matter.
- If both numbers are integers, compare them exactly.
- Otherwise compare them as 64-bit floats, bit for bit, so `-0.0` is not
  `0`.

A case with no answer, or with both, is broken. The Rust runner is
`tests/suite.rs`.
