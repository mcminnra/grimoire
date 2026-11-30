// NOTE: These types mirror the serialized Rust `AppError` in `src-tauri/src/error.rs`. Keep them in sync by hand.

/** What went wrong. Mirrors `AppError::kind()`. */
export type AppErrorKind =
  | "logDirMissing"
  | "notFound"
  | "invalidFileName"
  | "invalidLog"
  | "conflict"
  | "io"
  | "internal";

/**
 * App-wide error. Mirrors `AppError`.
 *
 * @remarks
 * Every failure from our command code rejects with this shape. Tauri itself can still reject with a plain string before a command runs, for missing or mistyped arguments or unmanaged state, which {@link isAppError} rules out.
 */
export interface AppError {
  kind: AppErrorKind;
  message: string;
}

/**
 * Narrows a caught value to an {@link AppError}.
 *
 * @param e - Value from a `catch` block.
 * @returns True when `e` has the `{ kind, message }` shape of an {@link AppError}.
 */
export function isAppError(e: unknown): e is AppError {
  return (
    typeof e === "object" &&
    e !== null &&
    typeof (e as AppError).kind === "string" &&
    typeof (e as AppError).message === "string"
  );
}
