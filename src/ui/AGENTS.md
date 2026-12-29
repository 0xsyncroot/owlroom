# Frontend (`src/ui/`)

React + TypeScript (strict) + Zustand + CSS modules, built with Vite and Bun, tested with vitest (not Jest).

## Checks

Run these from the repo root after any change here, test files included:

```bash
make typecheck lint-ui test-ui   # bunx tsc -b, lint:css + ESLint, vitest
make test-ui T=src/path/to/file.test.ts
```

vitest compiles with esbuild and does **not** type-check, so tests can pass while types are broken. Run `make typecheck` as well.

## Rules

- **Types:** no `any`, `as any`, or `@ts-ignore`. `noUnusedLocals`, `noUnusedParameters` and `noFallthroughCasesInSwitch` are on.
- **State** that must survive navigation, workspace switching or event replay goes in the Zustand slices under `src/stores/slices/`, not in component-local state.
- **Tauri IPC** goes through the typed wrappers in `src/services/tauri/` (one module per domain; `services/tauri.ts` only re-exports them). Keep command names and payload shapes aligned with the Rust side, and don't add one-off `invoke` calls.
- **Colors:** every color is a `var(--token-name)` from `src/styles/theme.css`. Raw hex, `rgb()` or `rgba()` literals fail `bun run lint:css`. Allowed exceptions:
  - `rgba(var(--*-rgb), <alpha>)` for alpha layering
  - the `getPropertyValue(...) || "#..."` fallbacks in `theme.ts`
  - the CommandPalette `accentPreview` swatches
- **Strings:** user-visible strings use i18n keys from `src/locales/<lang>/`. Don't drop existing keys.
- **Layout:** macOS uses an overlay title bar (`titleBarStyle: "Overlay"`), which affects layout near the top of the window.
- **Preserve workflows:** each of these is a regression unless the task asks for it:
  - a removed button or context-menu action
  - changed keyboard behavior
  - lost selection
  - broken scrolling or terminal sizing
  - reordered tabs or sessions
  - a missing loading or error state
- **God files:** keep diffs in the frontend god files (root `AGENTS.md`) surgical. Extract a child component, hook or pure helper instead.

## UI primitives and the refresh rules

The design-system rules every new or touched screen follows. Tokens live in `src/styles/theme.css`; primitives live in `src/components/ui/` (import from `components/ui`).

- **Use the primitives.** Don't hand-roll these:
  - `SessionDot` (`components/sessions/SessionDot.tsx`; `SignDot` when the state is known already): the state of a session, everywhere a session is listed or named. One round dot, 8px: red an error, yellow needs a decision, purple this person is tagged there, grey works, or a helper it started still does after the turn (it beats once a second), blue finished and not seen yet, a still grey ring when only a command that it started still runs, nothing when there is no news; the first that holds in this order. The row of the open session has it too: without it, people took a session at work for an idle one. The user chose this. Who *else* is tagged is shown nowhere: that person gets a notice, and the user found "Waiting for Mai" wrong and without use. The words are in its tooltip and spoken name, or beside it. In a list it stands at the right end of the row. The rules are in `components/sessions/sessionRowState.ts`.
  - `WorkingSign`: four coral dots that turn once a second, before the line at the end of a conversation that says what Claude does.
  - `AgentStatus`: the 3×3 pixel glyph for the state of what runs inside a session or a factory, like a task, a subagent or a worker (`running`, `needs-you`, `plan`, `done`, `stopped`, `idle`, `sleeping`). Map app state with `agentStatusState()` in `utils/agentStatusState.ts`; `SessionStatusIcon` already wraps it. It is never a spinner.
  - `Icon`: every chrome glyph, `<Icon name="search" />` with a typed `IconName`. Sizes: 16 (default) in toolbars and menus, 14 in rows and the file tree, 12 only for CI check marks next to mono text. Colour is `currentColor`: `--text-muted` at rest, `--text-primary` on hover or selected; never coral (a primary button's icon takes the button's text colour). Decorative by default; pass `label` when the glyph is the only name for a control. Glyphs live in `components/ui/glyphs/glyphs.json`, drawn on the 16 grid (1.5px square-capped stroke, 0/45/90° only, octagons not circles, filled square nodes) and named for the job (`rail`, `thinking`), not the drawing. To add one, edit the JSON and run `bun run gen:glyphs`; `Icon.test.tsx` fails on a stale `glyphs.generated.ts` or a rule break.
  - `LoadingLabel`: loading that isn't an agent (fetching a diff, saving). A word (default `common:loading_label`), then after 1s the elapsed time in mono. No spinner.
  - `Mascot`: the five state poses (`idle`, `working`, `done`, `needs-you`, `offline`) at 32, 48, 64 or 96px, never smaller. Idle for empty states (including a modal that found nothing) and a quiet dashboard, working while an agent runs or while a whole modal or empty state is only a wait (scanning worktrees, detecting MCP servers, preparing a workspace environment; pair it with `LoadingLabel`, and use `ModalMascotState` in modals at 48px), done for work to review, needs-you on the needs-you panel, offline for a lost remote. Each SVG in `components/ui/mascot/` animates itself and honours reduced motion; they must stay identical to `assets/mascot/` (`Mascot.test.tsx` checks). The tray icon is separate.
  - Don't import from `lucide-react`, except its `icons` map through `useLucideIcons` in `IconPicker` / `RepoIcon` (a user's identity choice; the map is loaded on first use, never in the entry). Provider marks (Claude, Codex, Copilot, Antigravity) stay as given, monochrome beside text.
  - `Button` (`primary` / `secondary` / `ghost` / `destructive`, `sm` / `md`), `ToggleChip` (toolbar pill, `aria-pressed`), `Switch` (an on/off option at the right end of a row, `role="switch"`, neutral when on; not a checkbox), `Select` (the system's own menu in a field; `quiet` shows only words, for a choice beside something bigger), `FilterChip` (label + mono count; a toggle with `aria-pressed` on its own, a radio inside `FilterChipGroup`, which supplies `role="radiogroup"`, roving tabindex and arrow keys), `SegmentedControl` (`role="radiogroup"`, arrow keys), `Surface` (level 2 or 3), `StatTile`, and `MenuSurface` / `MenuSection` / `MenuItem` (`role="menu"`; pass `focusOnOpen` and `onClose`, or use `useMenuKeyboard` on your own `role="menu"` element, for focus-on-open, arrows, Escape and focus restore).
- **Accent budget.** Coral (`--accent-primary`) marks only a running agent inside a session, the one primary action on screen, and the one highlighted data mark (`--data-highlight`). Coral text uses `--accent-text`. Counts, costs, captions, sparklines and churn are never coral.
- **Elevation ladder.** 0 `--app-bg`; 1 `--sidebar-bg` + `--sidebar-border`; 2 `--surface-raised` + `--border-subtle` + `--edge-highlight` (cards, tiles); 3 `--surface-overlay` + `--border-subtle` + `--shadow-md` (menus) or `--shadow-lg` (modals). Never nest level 2 in level 2; use `--hover-bg` washes or dividers inside a card.
- **Type tokens.** Use the `--type-<style>-size` / `-lh` / `-weight` tokens (`micro`, `caption`, `body`, `body-strong`, `title`, `title-lg`, `metric`, `code`, `meta`, `wordmark`, `pixel-moment`) and no sizes in between; 11px is the floor. Numbers, costs, tokens, branches and paths are `--font-mono` with `font-variant-numeric: tabular-nums`. `--font-display` (Silkscreen) is for brand moments only.
- **Churn** uses `--diff-added-text` / `--diff-removed-text` and a real minus sign (−).
- **Sentence case** for every label, button and section header. No uppercase tracked labels.
- **Focus** on interactive primitives is a 2px `--focus-ring` outline at a 2px offset.
- **Motion.** Only the signs of work loop (`AgentStatus`, `SessionDot`, `WorkingSign`), apart from the `Mascot` poses' own motion. Global keyframes `spin`, `fadeIn`, `fadeUp` and `pulse` live in `theme.css`; CSS modules hash bare animation names, so reference them as `animation: global(fadeUp) …`. Respect `prefers-reduced-motion`. It must stay smooth without a GPU:
  - No `backdrop-filter`, `filter: blur()` or `will-change`; no `mask-image` on something that scrolls. `softwareRendering.test.ts` checks the first two.
  - Shadows on menus, dialogs and docked bars, not on rows or cards in a scrolling list.
  - Animate and transition only `opacity`, `transform` and colours, never a size or `box-shadow`.
  - Write a loop as a CSS animation with `infinite`; `utils/steppedLoops.ts` moves all of them once a second, in the same frame as the seconds counters, and stops when the window is hidden. So a loop lasts a whole number of seconds and its pictures at 0s, 1s, 2s… differ. Only a `linear` loop gets 15 pictures a second, because something that turns jerks otherwise: each costs a frame of the whole window, so use it only for what turns while an agent works (`WorkingSign`, `WorkflowStatusPill`). No loop while nothing happens.
  - A list that can hold hundreds of rows draws only the ones in view (`useWindowedRows`), and reads what background sessions change through `usePacedStore` (at most 4 updates a second). Example: `components/dashboard/SessionList.tsx`.
  - Anything that counts seconds uses `useNow` or `subscribeSecond` (`hooks/useNow.ts`), not its own interval.
- **New theme tokens** go in the first `:root` block, in `THEMEABLE_VARS` (`utils/theme.ts`) when they are colours, and must derive per theme, including user JSON / Base16 themes (`data-user-theme`; see the derived rule after `:root`). `utils/themeTokenParity.test.ts` and `utils/themeContrast.test.ts` (contrast floors per built-in theme) enforce this.
- **Fonts are bundled** (`@font-face` at the top of `theme.css`). Don't add font CDN links.

## Tests

- Use `describe` / `it` / `expect`.
- Reset Zustand state with `useAppStore.setState()` in `beforeEach`.
- No test database: frontend tests cover pure state and logic. Move behavior-heavy UI logic into pure helpers and test those.
- Build fixtures from the real type definitions (for example `TerminalTab` in `types/terminal.ts`); never guess field names. Reuse the `make*` helpers in nearby test files.
