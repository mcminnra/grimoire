import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppError } from "$lib/error";
import { EVENTS } from "$lib/event";

// NOTE: These types mirror the serialized Rust types in `src-tauri/src/collection/` (metadata.rs, view.rs, error.rs) and the commands in `src-tauri/src/commands.rs`. Keep them in sync by hand.

/** Every status the backend accepts, in display order. */
export const STATUSES = [
  "backlog",
  "playing",
  "played",
  "abandoned",
  "completed",
  "completed+",
  "mastered",
] as const;

/** Where a game sits in the user's play history. */
export type Status = (typeof STATUSES)[number];

/** A 1 to 5 rating. Mirrors the `Rating` value object. */
export type Rating = 1 | 2 | 3 | 4 | 5;

/** Why a log didn't load cleanly. Mirrors `LogError::kind()`. */
export type LogErrorKind = "io" | "parse";

/** Mirrors `LogError`. `message` may span several lines with a source snippet. */
export interface LogError {
  kind: LogErrorKind;
  message: string;
}

/** Play history from the `log:` frontmatter block. Dates are `YYYY-MM-DD`. */
export interface LogDetails {
  status: Status | null;
  rating: Rating | null;
  playedPlatform: string | null;
  started: string | null;
  finished: string | null;
  achievementPercent: number | null;
  hoursPlayed: number | null;
  revisit: boolean | null;
}

/**
 * External provider IDs from the `provider_ids:` frontmatter block.
 * Rust sends `u64`, safe here while IDs stay under `Number.MAX_SAFE_INTEGER`.
 */
export interface ProviderIds {
  steam: number | null;
  igdb: number | null;
}

/** Validated frontmatter of a log. Mirrors `LogMetadata`. */
export interface LogMetadata {
  title: string;
  tags: string[] | null;
  details: LogDetails;
  providerIds: ProviderIds;
}

/** A log as the backend exposes it. Mirrors `LogView`. `fileName` is its unique key. */
export interface LogView {
  fileName: string;
  /** Full file contents. Null only when the file couldn't be read at all. */
  source: string | null;
  /** Parsed frontmatter, or only a title from the file stem when the frontmatter couldn't be parsed. */
  metadata: LogMetadata;
  /** Text after the frontmatter, the whole file when the frontmatter couldn't be parsed, or empty when the file couldn't be read. */
  body: string;
  /** Why the log didn't load cleanly. Bad or missing fields are dropped without one. */
  error: LogError | null;
}

/**
 * Fetches every log from the backend.
 *
 * @returns All logs, including ones with errors, sorted by file name.
 * @throws {@link AppError}
 * - `internal` if the backend store lock is poisoned.
 */
export function getLogs(): Promise<LogView[]> {
  return invoke<LogView[]>("get_logs");
}

/**
 * Fetches one log from the backend.
 *
 * @param fileName - Key of the log to fetch.
 * @returns The log, or null if no log has that file name.
 * @throws {@link AppError}
 * - `internal` if the backend store lock is poisoned.
 */
export function getLog(fileName: string): Promise<LogView | null> {
  return invoke<LogView | null>("get_log", { fileName });
}

/**
 * Re-reads one log from disk instead of trusting the backend's copy.
 *
 * @remarks
 * Updates the backend store and emits {@link EVENTS} `logChanged` if the file changed, appeared, or was deleted.
 *
 * @param fileName - Key of the log to reload. Works for files the backend hasn't seen yet.
 * @returns The log as it is on disk now, or null if the file is gone.
 * @throws {@link AppError}
 * - `invalidFileName` if `fileName` isn't a single `.md` file name.
 * - `logDirMissing` if the log directory is gone. The backend store is left as it was.
 * - `internal` if the backend store lock is poisoned, the emit fails, or a store invariant breaks.
 */
export function reloadLog(fileName: string): Promise<LogView | null> {
  return invoke<LogView | null>("reload_log", { fileName });
}

/**
 * Writes new source to a log's file.
 *
 * @remarks
 * Only writes a source whose metadata can be read, and only if the file on disk still matches `expected`, so an edit made elsewhere is never overwritten. Bad field values still save, they aren't errors. The backend re-parses the log and emits {@link EVENTS} `logChanged`.
 *
 * @param fileName - Key of the log to save.
 * @param source - Full new file contents.
 * @param expected - The source the editor loaded from disk.
 * @returns The re-parsed log, always without an `error`.
 * @throws {@link AppError}
 * - `notFound` if no log has that file name.
 * - `logDirMissing` if the log directory is gone. Nothing is written.
 * - `invalidLog` if `source` has a missing or unclosed fence, malformed YAML, or YAML that isn't a mapping. Nothing is written. `message` has the YAML error and its line.
 * - `conflict` if the file changed or was deleted on disk since `expected` was loaded. Nothing is written.
 * - `io` if the file can't be read for the check or the write fails.
 * - `internal` if the backend store lock is poisoned, the emit fails, or a store invariant breaks. A failed emit happens after the write, so the file is already saved.
 */
export function saveLog(fileName: string, source: string, expected: string): Promise<LogView> {
  return invoke<LogView>("save_log", { fileName, source, expected });
}

/**
 * Subscribes to backend log changes.
 *
 * @param handler - Called with the changed log's file name.
 * @returns A promise of the unsubscribe function. Await it before calling.
 */
export function onLogChanged(handler: (fileName: string) => void): Promise<UnlistenFn> {
  return listen<string>(EVENTS.logChanged, (event) => handler(event.payload));
}
