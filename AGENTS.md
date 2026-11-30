- NEVER write to a log directory. Only read.

## Rust doc comments

- Summary is one short sentence on the first line. Functions start with a third-person verb ("Returns", "Parses"), types and constants use a noun phrase. End with a period.
- Extra detail goes in a separate paragraph after a blank `///` line.
- Fallible functions get a `# Errors` section. Functions that can panic get `# Panics`.
- `# Errors` is always a bulleted list, one error per bullet: ``- [`AppError::NotFound`] if no log has that file name.`` Use ``- Propagates [`fn_name`] errors ...`` for passed-through errors.
- Link types and functions with ``[`Type`]``.
- No `TODO`/`NOTE` codetags inside doc comments. Put them in a plain `//` comment.
- Don't hard-wrap doc comment lines.

## TypeScript doc comments

Use TSDoc (https://tsdoc.org), not JSDoc. Types come from the TS signature, never from `{braces}` in tags.

- Summary is one short sentence. Functions start with a third-person verb ("Fetches", "Returns"). End with a period.
- Extra detail goes in an `@remarks` block after a blank ` *` line, not in a second summary paragraph.
- `@param name - description`, with the hyphen. `@returns description`, no hyphen.
- Reference symbols with `{@link Name}`. Use plain backticks for Rust names and things that aren't importable symbols.
- One `@throws` block per error type, starting with `{@link Type}`, then a bulleted list with one condition per bullet, mirroring the Rust `# Errors` bullets. Use `- Propagates {@link fnName} errors.` for passed-through errors.

  ```ts
  /**
   * @throws {@link AppError}
   * - `notFound` if no log has that file name.
   * - `io` if the write fails.
   */
  ```
- A `type` import used only by `{@link}` is fine. It keeps the link resolvable in editor hovers.
