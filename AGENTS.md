- NEVER write to a log directory. Only read.

## Rust doc comments

- Summary is one short sentence on the first line. Functions start with a third-person verb ("Returns", "Parses"), types and constants use a noun phrase. End with a period.
- Extra detail goes in a separate paragraph after a blank `///` line.
- Fallible functions get a `# Errors` section. Functions that can panic get `# Panics`.
- `# Errors` is always a bulleted list, one error per bullet: ``- [`AppError::NotFound`] if no log has that file name.`` Use ``- Propagates [`fn_name`] errors ...`` for passed-through errors.
- Link types and functions with ``[`Type`]``.
- No `TODO`/`NOTE` codetags inside doc comments. Put them in a plain `//` comment.
- Don't hard-wrap doc comment lines.
