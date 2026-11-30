import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppError } from "$lib/error";

// NOTE: These names mirror `AppEvent::name()` in `src-tauri/src/event.rs`. Keep them in sync by hand.

/** Name of every event the backend emits, keyed by the `AppEvent` variant it mirrors. */
export const EVENTS = {
  /** A log changed in the backend store: edited, created, or removed. Payload is its `fileName`. */
  logChanged: "log-changed",
  /** Backend work nobody asked for failed, e.g. the file watcher. Payload is an {@link AppError}. */
  error: "app-error",
} as const;

/**
 * Subscribes to errors from backend work nobody asked for, like the file watcher.
 *
 * @remarks
 * Command failures don't arrive here. They reject the command's own promise instead.
 *
 * @param handler - Called with each error.
 * @returns A promise of the unsubscribe function. Await it before calling.
 */
export function onAppError(handler: (error: AppError) => void): Promise<UnlistenFn> {
  return listen<AppError>(EVENTS.error, (event) => handler(event.payload));
}
