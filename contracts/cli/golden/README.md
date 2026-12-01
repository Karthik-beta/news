# Golden vectors for the approval hashes

`subject-sha.v1.json` lets a client that is not Rust (the C# Board) prove it hashes exactly like the
Rust one. An approval is bound to the SHA-256 of what Board showed; if a client's bytes differ by one
character the service answers `subject_changed` and nothing is approved. Every case lists the exact
bytes that are hashed and the digest, so a client can test its canonicaliser before it ever talks to
the service.

This folder is not a set of schemas: `news schema` does not serve it and the contract tests skip it.

## What is in a case

| Field | Meaning |
| --- | --- |
| `name` | What the case shows |
| `function` | Which hash: `gate_sha`, `subject_sha`, `form_sha`, `gate_open` (below) |
| `input_text` | The JSON text exactly as the Rust side parsed it, including number spellings such as `1e2` |
| `input` | The same value as this file spells it (numbers already normalised, so `1e2` reads `100.0`) |
| `canonical_bytes_utf8` | The string whose UTF-8 bytes are hashed, as a JSON string |
| `canonical_bytes_hex` | Those bytes in hex, for when a JSON string is not trusted to survive (it is ASCII-only escaped in this file, so it should) |
| `sha256_hex` | SHA-256 of the bytes, 64 lower-case hex digits |
| `shown_summary`, `subject_hash_hex` | `gate_open` only: what Chief stores as the summary, and the subject's own hash |

The file is ASCII only; a JSON parser returns the original strings. Compare digests as lower-case hex.
A client passes when, for every case, hashing the bytes of `canonical_bytes_utf8` gives `sha256_hex`
**and** its own canonicaliser, run on `input`, gives `canonical_bytes_utf8` byte for byte.

## The functions

* `gate_sha(summary, preview)`, the gate's `subject_sha` and what Board sends back with an answer
  (`news_core::tier::gate_sha`; Board: `shown_gate_sha`). Hash the canonical form of the object
  `{"preview": P, "summary": S}`. `S` is the gate's `summary` exactly as the service sent it (it already
  contains `subject_hash`, `subject_items` and `whole_subject`; do not add, drop or reorder anything).
  `P` is the gate's `preview`, but a missing preview and a JSON `null` preview both give `null`.
  The `preview` key is always written, so a gate with no preview hashes `{"preview":null,"summary":…}`.
* `subject_sha(subject)`: the canonical form of the subject value itself. Used by publishers and by
  `gate_open`; a Board client does not normally need it.
* `form_sha(form)`: the canonical form of the form value itself, what Board recomputes before
  `form.submit`.
* `gate_open`: what Chief does when it opens a gate (`news_chief::gates::shown_summary` then `gate_sha`):
  start from the producer's `summary`; **only if it is a JSON object** set `subject_hash` to the hex
  `subject_sha` of the `subject`, remove any `subject_items`, set `subject_items` to the subject's
  `items` if the subject has that key, and set `whole_subject` to the boolean. A summary that is not an
  object is shown as it is. The result is `shown_summary`; the digest is `gate_sha(shown_summary,
  preview)`. A producer cannot forge `subject_hash`, `subject_items` or `whole_subject`: they are
  overwritten or dropped (the cases show it). Board never runs this; it hashes the stored
  `shown_summary` it is given. These cases pin down the server half.

## Canonical form, byte for byte

This is what `serde_json::to_vec` writes for a `serde_json::Value` (default features: no
`preserve_order`, no `arbitrary_precision`). A client parses the JSON it received into a tree, then
writes the tree like this. Never hash the received text.

1. **No whitespace** anywhere: no space after `:` or `,`, no newline. Output is UTF-8, no BOM, no trailing newline.
2. **Object keys sorted**, at every depth, by their UTF-8 bytes (equivalently, by Unicode code point),
   ascending. This is ordinal: no culture, no case folding, no normalisation. It is **not** UTF-16
   code-unit order: U+E000 sorts before U+1F600 here, while in UTF-16 the emoji's surrogate `D83D`
   sorts before `E000` (a C# `string.CompareOrdinal` gets this wrong; compare UTF-8 bytes or use
   `Rune`s). Case matters (`B` before `a`), `""` sorts first.
3. **Duplicate keys**: the last value wins, at parse time, before anything is written (`{"a":1,"a":3}` is `{"a":3}`).
4. **Arrays** keep their order. **Values** are `null`, `true`, `false` in lower case.
5. **Strings** are written between `"` and `"`, as UTF-8, with only these escapes:
   `"` → `\"`, `\` → `\\`, U+0008 → `\b`, U+000C → `\f`, U+000A → `\n`, U+000D → `\r`, U+0009 → `\t`,
   and every other code point below U+0020 → `\u00xx` with four **lower-case** hex digits (`\u001f`).
   Everything else is written raw: `/` is not escaped, U+007F is raw, **U+2028 and U+2029 are raw**,
   and all non-ASCII text (Devanagari, emoji, combining marks, zero-width characters, U+FFFF) is
   raw UTF-8, never `\uXXXX`. Text is not normalised: NFC `é` and NFD `e` + U+0301 hash differently.
   Input escapes (`A`, `\/`, surrogate pairs `😀`) are decoded first, so `"A"` and
   `"A"` are the same value. (A lone surrogate is rejected by serde_json, so cannot reach a hash.)
   Object keys are written the same way as strings.
6. **Numbers**, the part clients get wrong. serde_json keeps a number as one of three things, chosen
   when it parses the text (the workspace builds serde_json with `float_roundtrip`, so a decimal is
   parsed to the nearest double with correct rounding; a client must parse it the same way, as .NET's
   `double.Parse` does):
   * a written integer (no `.`, no `e`/`E`) in the range -9223372036854775808 to 18446744073709551615
     stays an integer and is written as plain decimal digits, `-` for negatives, no `+`, no leading zeros
     (`-0` is the exception, below);
   * any other number (it has `.` or `e`/`E`, or an integer outside that range) becomes an IEEE-754
     double, rounded to nearest, and is written with the **shortest digits that read back to the same
     double** (shortest round-trip, as `zmij`, which serde_json 1.0.154 uses), in this layout, with `n` the position of the decimal point relative to the digits
     (`n = digits + exponent10`): if `-5 < n <= 16` positional notation, always with a fractional part
     (`1.0`, `100.0`, `0.1`, `0.00001`, `1000000000000000.0` for 1e15); otherwise scientific:
     one digit, then `.` and the rest only if there is more than one digit, then `e` and the exponent
     with its sign always written (`e+16`, `e-6`), no leading zeros (`1e+16`, `1.5e+16`, `1e-6`, `1.2345678901234567e+20`,
     `5e-324`). **Version pin:** the `+` in the exponent is serde_json 1.0.154 behaviour (older releases, via `ryu`, wrote `1e16`); CI compares the file with what the locked version writes, so a Cargo.lock bump that changes this fails the test and is a break for every client.
   * `1e2`, `1E2`, `1e+2` and `100.0` are all the double 100 and are written `100.0`; `1` stays `1`.
     `0.1e1` is `1.0`. An integer that does not fit (`18446744073709551616`) is rounded to a double and
     written `1.8446744073709552e+19`.
   * `-0` and `-0.0` are the double negative zero and are written `-0.0`; `0` is the integer `0`.
   * NaN and infinities do not exist in JSON and cannot occur.
   A client that holds numbers as text must apply exactly this; one that holds them as doubles must
   keep integers as integers (`long`/`ulong`) and use the shortest round-trip format with the layout
   above (C#'s `double.ToString("R")` is **not** the same layout). Numbers on pages are strings or
   integers by design, so floats are rare; the vectors are here so the day one appears it hashes right.

## Regenerating

The test `the_golden_vectors_match_what_the_hash_functions_give` in
`cli/crates/news-chief/tests/subject_sha_golden.rs` rebuilds this file and fails on any difference.
After a deliberate change run it with `NEWS_UPDATE_GOLDEN=1` (in `cli/`: `cargo test -p news-chief
--test subject_sha_golden`). Changing what any hash covers invalidates every open approval and every
client: add `subject-sha.v2.json` and keep v1 until no client uses it, rather than editing v1.
