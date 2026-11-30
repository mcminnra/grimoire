import { isAppError, type AppError } from "$lib/error";

// NOTE: module-level state is safe here only because the app never server-renders (`ssr = false`)

/**
 * The latest error nobody else handles, shown in the app-wide banner.
 *
 * @remarks
 * Whoever starts a piece of work handles its error. This store takes what's left: backend `app-error` events and command failures with no caller to handle them.
 */
class ErrorStore {
  /** The error the banner shows, or null when there's nothing to show. A newer error replaces it. */
  latest = $state<AppError | null>(null);

  /**
   * Shows `e` in the banner and logs it to the console.
   *
   * @param e - An {@link AppError} from the backend, or anything else that was thrown.
   */
  report(e: unknown): void {
    console.error(e);
    this.latest = isAppError(e) ? e : { kind: "internal", message: String(e) };
  }

  /** Hides the banner until the next error. */
  dismiss(): void {
    this.latest = null;
  }
}

/** The app's single error store. */
export const errorStore = new ErrorStore();
