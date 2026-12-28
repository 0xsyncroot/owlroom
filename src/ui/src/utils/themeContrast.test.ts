// Contrast floors for the refresh tokens in every built-in theme. Resolves
// each theme's custom properties from theme.css with the same cascade the
// browser applies (utils/themeCssModel.ts) and checks the WCAG ratios.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { builtinThemeIds, contrast, evalColor, over, resolveTokens } from "./themeCssModel";

const css = readFileSync(join(__dirname, "../styles/theme.css"), "utf8");

// border-subtle and data-track are hairlines, not text. Default Dark's exact
// design values (border-subtle on surface-raised) measure 1.059:1, so the
// floor sits just under that rather than failing the reference theme.
const HAIRLINE_MIN = 1.055;

function surfaces(theme: string) {
  const env = resolveTokens(css, { theme });
  const c = (token: string) => evalColor(`var(--${token})`, env);
  const app = over(c("app-bg"), [0, 0, 0, 1]);
  const on = (token: string) => over(c(token), app);
  return {
    c,
    app,
    sidebar: on("sidebar-bg"),
    raised: on("surface-raised"),
    overlay: on("surface-overlay"),
  };
}

const ratio = (fg: ReturnType<typeof evalColor>, bg: ReturnType<typeof evalColor>) =>
  contrast(over(fg, bg), bg);

describe("refresh token contrast in every built-in theme", () => {
  const themes = builtinThemeIds(css);

  it("finds all built-in themes", () => {
    expect(themes.length).toBeGreaterThanOrEqual(13);
  });

  it.each(themes)("%s: --accent-text is at least 4.5:1 as text", (theme) => {
    const s = surfaces(theme);
    const t = s.c("accent-text");
    expect({
      app: ratio(t, s.app) >= 4.5,
      sidebar: ratio(t, s.sidebar) >= 4.5,
      raised: ratio(t, s.raised) >= 4.5,
    }, `app ${ratio(t, s.app).toFixed(2)} sidebar ${ratio(t, s.sidebar).toFixed(2)} raised ${ratio(t, s.raised).toFixed(2)}`)
      .toEqual({ app: true, sidebar: true, raised: true });
  });

  it.each(themes)("%s: --focus-ring is at least 3:1 on every surface", (theme) => {
    const s = surfaces(theme);
    const f = s.c("focus-ring");
    for (const [name, bg] of Object.entries({ app: s.app, sidebar: s.sidebar, raised: s.raised, overlay: s.overlay })) {
      expect(ratio(f, bg), `${theme} focus-ring on ${name}`).toBeGreaterThanOrEqual(3);
    }
  });

  it.each(themes)("%s: --data-base marks are at least 3:1 on app-bg", (theme) => {
    const s = surfaces(theme);
    expect(ratio(s.c("data-base"), s.app)).toBeGreaterThanOrEqual(3);
  });

  it.each(themes)("%s: --data-track and --border-subtle show on surface-raised", (theme) => {
    const s = surfaces(theme);
    expect(ratio(s.c("data-track"), s.raised), "data-track").toBeGreaterThanOrEqual(HAIRLINE_MIN);
    expect(ratio(s.c("border-subtle"), s.raised), "border-subtle").toBeGreaterThanOrEqual(HAIRLINE_MIN);
  });
});

describe("controls that must show in every built-in theme", () => {
  const themes = builtinThemeIds(css);

  // Button secondary and Settings buttons: the --hover-bg wash does the work,
  // because the border alone vanishes on an overlay in some dark themes.
  it.each(themes)("%s: a secondary button stands out from a card and a dialog", (theme) => {
    const s = surfaces(theme);
    for (const [name, bg] of Object.entries({ raised: s.raised, overlay: s.overlay })) {
      expect(ratio(s.c("hover-bg"), bg), `${theme} on ${name}`).toBeGreaterThanOrEqual(1.07);
    }
  });

  it.each(themes)("%s: a primary button is at least 3:1 on a dialog", (theme) => {
    const s = surfaces(theme);
    expect(ratio(s.c("accent-primary"), s.overlay)).toBeGreaterThanOrEqual(3);
  });

  it.each(themes)("%s: text and icons on the accent are at least 3:1", (theme) => {
    const s = surfaces(theme);
    expect(ratio(s.c("on-accent"), s.c("accent-primary"))).toBeGreaterThanOrEqual(3);
  });

  it("puts white on the coral of Default Dark, and leaves user themes as they were", () => {
    const onAccent = (theme: string, userScheme?: "dark" | "light") =>
      evalColor("var(--on-accent)", resolveTokens(css, { theme, userScheme }));
    expect(onAccent("default-dark")).toEqual([255, 255, 255, 1]);
    // A user theme brings its own accent, which can be too light for white.
    expect(onAccent("default-dark", "dark")).toEqual(onAccent("high-contrast"));
    expect(onAccent("default-light", "light")).toEqual(onAccent("default-light"));
  });

  it("gives everything that is filled with the accent this one text colour", () => {
    const components = join(__dirname, "../components");
    const wrong = readdirSync(components, { recursive: true, encoding: "utf8" })
      .filter((file) => file.endsWith(".css"))
      .flatMap((file) =>
        [...readFileSync(join(components, file), "utf8").replace(/\/\*[^]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
          .filter(([, , rule]) => /background(-color)?:\s*var\(--accent-primary\)/.test(rule))
          .filter(([, , rule]) => /(^|[\s;])color:(?!\s*var\(--on-accent\))/.test(rule))
          .map(([, selector]) => `${file}: ${selector.trim()}`),
      );
    expect(wrong).toEqual([]);
  });

  // SegmentedControl `.selected`: 10% of --text-primary on --sidebar-bg.
  it.each(themes)("%s: the selected segment stands out from its track", (theme) => {
    const s = surfaces(theme);
    const [r, g, b, a] = s.c("text-primary");
    expect(ratio([r, g, b, a * 0.1], s.sidebar)).toBeGreaterThanOrEqual(1.1);
  });

  // Dialogs map --text-dim to --text-muted; errors use the 70% mix.
  it.each(["default-dark", "default-light", "high-contrast"])("%s: dialog hints and errors are at least 4.5:1", (theme) => {
    const s = surfaces(theme);
    const env = resolveTokens(css, { theme });
    const error = evalColor("color-mix(in srgb, var(--status-stopped) 70%, var(--text-primary))", env);
    expect(ratio(s.c("text-muted"), s.overlay), "hint").toBeGreaterThanOrEqual(4.5);
    expect(ratio(error, s.overlay), "error").toBeGreaterThanOrEqual(4.5);
  });
});

describe("the dots of a session", () => {
  const signs = ["running", "done", "needs-you", "tagged", "failed"];

  it.each(builtinThemeIds(css))("%s: every dot is at least 3:1 on a row, also an open one", (theme) => {
    const s = surfaces(theme);
    const [r, g, b, a] = s.c("text-primary");
    const grounds = {
      app: s.app,
      sidebar: s.sidebar,
      hover: over(s.c("hover-bg"), s.sidebar),
      // `.wsSelected`: 14% of the text colour.
      open: over([r, g, b, a * 0.14], s.sidebar),
    };
    const weak = signs.flatMap((sign) =>
      Object.entries(grounds)
        .map(([name, bg]) => ({ name: `${sign} on ${name}`, value: ratio(s.c(`session-${sign}`), bg) }))
        .filter(({ value }) => value < 3)
        .map(({ name, value }) => `${name}: ${value.toFixed(2)}`),
    );
    expect(weak).toEqual([]);
  });
});

describe("people colours", () => {
  const people = Array.from({ length: 12 }, (_, i) => `person-${i + 1}`);

  it.each(builtinThemeIds(css))("%s: every person's name is at least 4.5:1 as text", (theme) => {
    const s = surfaces(theme);
    const rowHover = over(s.c("hover-bg"), s.sidebar);
    const input = over(s.c("chat-input-bg"), s.app);
    const grounds = { app: s.app, sidebar: s.sidebar, raised: s.raised, overlay: s.overlay, rowHover, input };
    for (const person of people) {
      for (const [name, bg] of Object.entries(grounds)) {
        expect(ratio(s.c(person), bg), `${theme} ${person} on ${name}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("gives twelve different colours, also on a light user theme", () => {
    for (const env of [
      resolveTokens(css, { theme: "default-dark" }),
      resolveTokens(css, { theme: "default-light", userScheme: "light" }),
    ]) {
      expect(new Set(people.map((person) => env[person])).size).toBe(12);
    }
    expect(resolveTokens(css, { theme: "default-light", userScheme: "light" })["person-1"])
      .not.toBe(resolveTokens(css, { theme: "default-dark" })["person-1"]);
  });
});

const SYNTAX = ["keyword", "string", "number", "comment", "function", "type", "variable", "operator"];

describe("default-light text that must stay readable", () => {
  // Code blocks sit on --chat-input-bg, the file viewer on --app-bg.
  it.each(SYNTAX)("--syntax-%s is at least 4.5:1 on light code backgrounds", (name) => {
    const s = surfaces("default-light");
    const color = s.c(`syntax-${name}`);
    for (const token of ["chat-input-bg", "app-bg"]) {
      expect(ratio(color, over(s.c(token), s.app)), `${name} on ${token}`).toBeGreaterThanOrEqual(4.5);
    }
  });
});

describe("default-light on tinted grounds", () => {
  const s = surfaces("default-light");
  const input = over(s.c("chat-input-bg"), s.app);

  it.each(SYNTAX)("--syntax-%s is at least 4.5:1 in an added and in a removed line", (name) => {
    for (const ground of [input, s.app]) {
      for (const line of ["diff-added-bg", "diff-removed-bg"]) {
        expect(ratio(s.c(`syntax-${name}`), over(s.c(line), ground)), line).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("keeps the signs, the numbers of lines and the counts of a diff at 4.5:1", () => {
    expect(ratio(s.c("diff-added-text"), over(s.c("diff-added-bg"), input))).toBeGreaterThanOrEqual(4.5);
    expect(ratio(s.c("diff-removed-text"), over(s.c("diff-removed-bg"), input))).toBeGreaterThanOrEqual(4.5);
    expect(ratio(s.c("diff-line-number"), s.app)).toBeGreaterThanOrEqual(4.5);
    expect(ratio(s.c("badge-done"), s.sidebar)).toBeGreaterThanOrEqual(4.5);
    expect(ratio(s.c("accent-warning"), s.sidebar)).toBeGreaterThanOrEqual(4.5);
  });

  it.each(["text-muted", "text-dim"])("--%s is at least 4.5:1 on a hovered and on the open row", (token) => {
    const [r, g, b, a] = s.c("text-primary");
    expect(ratio(s.c(token), over(s.c("hover-bg"), s.sidebar))).toBeGreaterThanOrEqual(4.5);
    expect(ratio(s.c(token), over([r, g, b, a * 0.14], s.sidebar))).toBeGreaterThanOrEqual(4.5);
  });
});

describe("the beat of the running dot", () => {
  it.each(["default-dark", "default-light"])("%s: its weak half is at least 3:1 on the sidebar", (theme) => {
    const s = surfaces(theme);
    const [r, g, b, a] = s.c("session-running");
    const low = Number(resolveTokens(css, { theme })["session-beat-low"]);
    expect(ratio([r, g, b, a * low], s.sidebar)).toBeGreaterThanOrEqual(3);
    expect(low).toBeLessThan(0.8);
  });
});

describe("terminal text", () => {
  it("is lifted to a readable contrast in light themes only", () => {
    const least = (theme: string) => resolveTokens(css, { theme })["terminal-min-contrast"];
    expect(least("default-dark")).toBe("1");
    expect(least("default-light")).toBe("4.5");
    expect(least("solarized-light")).toBe("4.5");
  });
});

describe("sidebar branch line", () => {
  // Every row, sleeping ones included, draws its branch in --text-dim.
  it.each(["default-dark", "default-light"])("%s: --text-dim is at least 4.5:1 on the sidebar", (theme) => {
    const s = surfaces(theme);
    expect(ratio(s.c("text-dim"), s.sidebar)).toBeGreaterThanOrEqual(4.5);
  });

  it("gives sleeping rows no fainter branch colour of their own", () => {
    const sidebar = readFileSync(join(__dirname, "../components/sidebar/Sidebar.module.css"), "utf8");
    expect(sidebar).not.toMatch(/\.wsSleeping[^{]*\.wsBranch/);
  });
});

describe("platform values", () => {
  it("apply on that platform only, whatever the theme", () => {
    for (const theme of builtinThemeIds(css)) {
      const height = (platform?: string) => resolveTokens(css, { theme, platform })["workspace-header-h"];
      expect(height("mac"), theme).toBe("54px");
      expect(height("windows"), theme).toBe(height());
      expect(height(), theme).not.toBe("54px");
    }
  });
});
