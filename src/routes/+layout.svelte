<script lang="ts">
    import "../app.css";
    import { page } from "$app/state";
    import X from "@lucide/svelte/icons/x";
    import { errorStore } from "$lib/errorStore.svelte";
    import { onAppError } from "$lib/event";
    import { onLogChanged } from "$lib/log";
    import { logStore } from "$lib/logStore.svelte";
    import { css } from "styled-system/css";
    import { flex } from "styled-system/patterns";

    let { children } = $props();

    // Refetch just the changed log whenever the backend reports one
    $effect(() => {
        // NOTE: nobody awaits this refresh, so its failure goes to the banner instead of vanishing
        const unlisten = onLogChanged((fileName) =>
            logStore.refresh(fileName).catch((e) => errorStore.report(e)),
        );
        return () => {
            unlisten.then((stop) => stop());
        };
    });

    // Show backend errors from work nobody asked for, like the file watcher
    $effect(() => {
        const unlisten = onAppError((error) => errorStore.report(error));
        return () => {
            unlisten.then((stop) => stop());
        };
    });

    const navItems = [
        { href: "/games", label: "Games" },
        { href: "/stats", label: "Stats" },
    ];
</script>

<div
    class={flex({
        direction: "column",
        h: "screen",
        bg: "ink.900",
        color: "bone.50",
    })}
>
    <header
        class={flex({
            align: "center",
            gap: "4",
            h: "8",
            flexShrink: "0",
            px: "3",
            bg: "ink.800",
            borderBottomWidth: "1px",
            borderColor: "ink.700",
            userSelect: "none",
        })}
    >
        <span class={css({ fontSize: "sm", fontWeight: "bold" })}>Grimoire</span>

        <nav class={flex({ align: "center", gap: "1", h: "full" })}>
            {#each navItems as item (item.href)}
                <a
                    href={item.href}
                    aria-current={page.url.pathname.startsWith(item.href)
                        ? "page"
                        : undefined}
                    class={css({
                        px: "2",
                        py: "0.5",
                        fontSize: "xs",
                        color: "bone.200",
                        // NOTE: having hover skip current page
                        "&:not([aria-current=page]):hover": { bg: "ink.700", color: "bone.50" },
                        _currentPage: { bg: "arcane.800", color: "bone.50" },
                    })}
                >
                    {item.label}
                </a>
            {/each}
        </nav>
    </header>

    {#if errorStore.latest}
        <div
            role="alert"
            class={flex({
                align: "center",
                justify: "space-between",
                gap: "2",
                flexShrink: "0",
                px: "3",
                py: "1",
                fontSize: "xs",
                bg: "ember.900",
                color: "ember.100",
                borderBottomWidth: "1px",
                borderColor: "ember.800",
            })}
        >
            <span class={css({ whiteSpace: "pre-wrap" })}>{errorStore.latest.message}</span>
            <button
                type="button"
                onclick={() => errorStore.dismiss()}
                aria-label="Dismiss error"
                title="Dismiss error"
                class={css({
                    flexShrink: "0",
                    p: "0.5",
                    cursor: "pointer",
                    _hover: { bg: "ember.800" },
                    _focusVisible: { outline: "1px solid", outlineColor: "ember.100" },
                })}
            >
                <X size={14} />
            </button>
        </div>
    {/if}

    <main class={css({ flex: "1", minH: "0", overflow: "auto", p: "3" })}>
        {@render children()}
    </main>
</div>
