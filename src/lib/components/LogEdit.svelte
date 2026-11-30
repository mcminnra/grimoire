<!--
@component
Raw markdown editor for one log, frontmatter and body together.

Reads the file from disk on open instead of trusting the store, and saves only if disk still matches what was loaded. When the file changes on disk, a clean buffer follows it and a dirty one shows a bar with a Reload button.
-->
<script lang="ts">
    import { onMount } from "svelte";
    import { isAppError } from "$lib/error";
    import { onLogChanged, reloadLog, saveLog, type LogView } from "$lib/log";
    import { css } from "styled-system/css";
    import { flex } from "styled-system/patterns";

    let { fileName, onclose }: { fileName: string; onclose: () => void } = $props();

    /** Where the editor is: reading disk, editing, or unable to edit. */
    type Phase = "loading" | "ready" | "unreadable" | "gone" | "failed";

    let phase = $state<Phase>("loading");
    /** Source on disk when last loaded or saved, sent as `expected` on save. */
    let loaded = $state("");
    let draft = $state("");
    /** Shown under the buttons: a parse error after save, or why the log can't be edited. */
    let message = $state<string | null>(null);
    /** Disk changed under a dirty buffer, or a save hit a conflict. */
    let stale = $state(false);
    let saving = $state(false);

    const dirty = $derived(draft !== loaded);

    /**
     * Returns a readable message for anything thrown by a backend call.
     *
     * @param e - Value from a `catch` block.
     * @returns The `AppError` message, or the value as a string.
     */
    function describe(e: unknown): string {
        return isAppError(e) ? e.message : String(e);
    }

    /**
     * Replaces the buffer with what's on disk, discarding any draft.
     *
     * @param log - The log as {@link reloadLog} returned it, null if the file is gone.
     */
    function apply(log: LogView | null): void {
        stale = false;
        message = null;
        if (log === null) {
            phase = "gone";
        } else if (log.source === null) {
            phase = "unreadable";
            message = log.error?.message ?? "could not read file";
        } else {
            loaded = log.source;
            draft = log.source;
            phase = "ready";
        }
    }

    /** Reads the log from disk and replaces the buffer, discarding any draft. */
    async function load(): Promise<void> {
        try {
            apply(await reloadLog(fileName));
        } catch (e) {
            phase = "failed";
            message = describe(e);
        }
    }

    /** Follows a change on disk: replace a clean buffer, flag a dirty one. */
    async function onDiskChange(): Promise<void> {
        // NOTE: our own save emits `log-changed` too, possibly before `saveLog` resolves, so ignore events mid-save
        if (phase !== "ready" || saving) return;
        try {
            const log = await reloadLog(fileName);
            if (saving || log?.source === loaded) return;
            if (dirty) {
                stale = true;
            } else {
                apply(log);
            }
        } catch (e) {
            message = describe(e);
        }
    }

    /** Saves the draft if disk still matches what was loaded. Closes on a clean save. */
    async function save(): Promise<void> {
        if (phase !== "ready" || saving) return;
        saving = true;
        message = null;
        const source = draft;
        try {
            const log = await saveLog(fileName, source, loaded);
            loaded = source;
            // NOTE: bad field values aren't errors (decision 20), only unreadable frontmatter keeps the editor open
            if (log.error) {
                message = log.error.message;
            } else {
                onclose();
            }
        } catch (e) {
            if (isAppError(e) && e.kind === "conflict") {
                stale = true;
            } else {
                message = describe(e);
            }
        } finally {
            saving = false;
        }
    }

    /**
     * Saves on ⌘S or Ctrl+S instead of the browser's save dialog.
     *
     * @param event - Key event from the textarea.
     */
    function onkeydown(event: KeyboardEvent): void {
        if ((event.metaKey || event.ctrlKey) && event.key === "s") {
            event.preventDefault();
            void save();
        }
    }

    onMount(() => {
        void load();
        const unlisten = onLogChanged((changed) => {
            if (changed === fileName) void onDiskChange();
        });
        return () => {
            unlisten.then((stop) => stop());
        };
    });

    const button = css({
        px: "2",
        py: "0.5",
        fontSize: "xs",
        borderWidth: "1px",
        borderColor: "ink.700",
        bg: "ink.800",
        cursor: "pointer",
        _hover: { bg: "ink.700" },
        _disabled: { opacity: "0.5", cursor: "default" },
    });
</script>

<div class={flex({ direction: "column", h: "full", gap: "2" })}>
    {#if stale}
        <div
            role="alert"
            class={flex({
                align: "center",
                justify: "space-between",
                gap: "2",
                px: "2",
                py: "1",
                fontSize: "xs",
                bg: "ember.900",
                color: "ember.100",
            })}
        >
            <span>{fileName} changed on disk. Reload to see it and discard your edits.</span>
            <button type="button" class={button} onclick={load}>Reload</button>
        </div>
    {/if}

    {#if phase === "loading"}
        <p class={css({ color: "bone.300" })}>Loading {fileName}…</p>
    {:else if phase === "ready"}
        <textarea
            bind:value={draft}
            {onkeydown}
            spellcheck="false"
            aria-label="Raw markdown for {fileName}"
            class={css({
                flex: "1",
                minH: "0",
                w: "full",
                p: "2",
                resize: "none",
                fontFamily: "mono",
                fontSize: "sm",
                lineHeight: "relaxed",
                bg: "ink.900",
                color: "bone.50",
                borderWidth: "1px",
                borderColor: "ink.700",
                _focusVisible: { outline: "1px solid", outlineColor: "arcane.300" },
            })}
        ></textarea>
    {:else if phase === "gone"}
        <p class={css({ color: "bone.300" })}>{fileName} was deleted or renamed on disk.</p>
    {/if}

    <div class={flex({ align: "center", gap: "2" })}>
        {#if phase === "ready"}
            <button type="button" class={button} onclick={save} disabled={saving || !dirty}>
                {saving ? "Saving…" : "Save"}
            </button>
        {/if}
        <button type="button" class={button} onclick={onclose}>
            {phase === "ready" ? "Cancel" : "Close"}
        </button>
    </div>

    {#if message}
        <pre
            class={css({
                fontSize: "xs",
                whiteSpace: "pre-wrap",
                color: "ember.100",
            })}>{message}</pre>
    {/if}
</div>
