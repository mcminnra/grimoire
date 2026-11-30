import { error } from "@sveltejs/kit";
import { isAppError } from "$lib/error";
import { logStore } from "$lib/logStore.svelte";

// Tauri doesn't have a Node.js server to do proper SSR
export const ssr = false;

/**
 * Fills the log store from backend state once on boot.
 *
 * @remarks
 * Later changes arrive one log at a time through the `log-changed` listener in `+layout.svelte`.
 *
 * @throws `HttpError`
 * - A 500 from SvelteKit's `error` if the logs can't be loaded, which renders the error page.
 */
export async function load() {
  try {
    await logStore.load();
  } catch (e) {
    if (isAppError(e) && e.kind === "logDirMissing") {
      error(500, `${e.message}. Create it and restart Grimoire.`);
    }
    // NOTE: AppErrors are objects, so `${e}` alone would render as [object Object]
    const message = isAppError(e) ? e.message : String(e);
    error(500, `Failed to load game logs: ${message}`);
  }
}
