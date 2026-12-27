# Third-party notices

Owlroom is under the [Apache License 2.0](LICENSE). It ships work from other people. This page lists that work, first of all the parts whose license is not a plain MIT, Apache-2.0, BSD, ISC, Zlib or Unicode license.

The full list, with the version, the authors and the license text of every package, is long and changes with every update. This command writes it:

```sh
(cd src/ui && bun install --frozen-lockfile)
python3 .github/scripts/third_party_licenses.py > THIRD-PARTY-LICENSES.txt
```

Every release carries this file. If you give somebody a build that you made yourself, give them the file too.

## Code from other projects

| Work | Author | License |
|---|---|---|
| [Claudette](https://github.com/utensils/Claudette) 0.30.0, code and small icons in the app | Copyright (c) 2026 Utensils | MIT, text below |

The license of that code:

> Copyright (c) 2026 Utensils
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

## Rust crates

About 610 crates are linked into the app and its command line on Windows, Linux and macOS together. Most are "MIT OR Apache-2.0", MIT, Apache-2.0, BSD, ISC, Zlib or Unicode-3.0. These are different:

| Crates | License | What it means here |
|---|---|---|
| `symphonia` and its parts `symphonia-bundle-mp3`, `symphonia-codec-vorbis`, `symphonia-core`, `symphonia-format-riff`, `symphonia-metadata`, `symphonia-utils-xiph` (Windows only) | MPL-2.0 | Used unchanged. The source is on [crates.io](https://crates.io/crates/symphonia). |
| `cssparser`, `selectors`, `dtoa-short`, `option-ext` | MPL-2.0 | Used unchanged. The source is on [crates.io](https://crates.io). |
| `webpki-roots` | CDLA-Permissive-2.0 | Mozilla's list of root certificates. The license text goes with it. |
| `clipboard-win`, `error-code` (Windows only) | BSL-1.0 | |
| `notify` | CC0-1.0 | |
| `aws-lc-sys`, `ring` | ISC, Apache-2.0, MIT and BSD-3-Clause parts | Cryptography that comes from BoringSSL and OpenSSL. |

MPL-2.0 is a copyleft license for single files: whoever changes one of those files must publish the changed file. Owlroom changes none of them. The rest of the app keeps its own license.

Some crates bring code in other languages:

| Work | Author | License |
|---|---|---|
| SQLite, in `libsqlite3-sys` | D. Richard Hipp and others | Public domain |
| Luau, in `luau0-src` | Copyright (c) 2019-2025 Roblox Corporation, Copyright (c) 1994-2019 Lua.org, PUC-Rio | MIT |
| Oniguruma, in `onig_sys` | Copyright (c) 2002-2021 K. Kosako | BSD-2-Clause |
| WebView2 loader, in `webview2-com-sys` (Windows only) | Copyright (C) Microsoft Corporation | BSD-3-Clause |

The Windows download with `offline` in its name also has Microsoft's own installer of the WebView2 Runtime, unchanged. Microsoft [lets apps bring it along](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution); its own license terms apply.

The Windows installer is made with [NSIS](https://nsis.sourceforge.io/License) (zlib/libpng license).

## Packages in the window

About 325 npm packages are used for the window. Most are MIT, ISC, BSD or Apache-2.0. These are different or need a word:

| Work | Author | License |
|---|---|---|
| [DOMPurify](https://github.com/cure53/DOMPurify) | Cure53 and others | MPL-2.0 or Apache-2.0; used here under Apache-2.0 |
| [PDF.js](https://github.com/mozilla/pdf.js) | Mozilla | Apache-2.0 |
| [Monaco Editor](https://github.com/microsoft/monaco-editor) | Microsoft Corporation | MIT; its own list of notices is in the full file |
| [Codicons](https://github.com/microsoft/vscode-codicons), the icon font in Monaco | Microsoft Corporation | [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/); used unchanged |

## Fonts

All three are under the SIL Open Font License 1.1 and are shipped unchanged. The font files may not be sold by themselves.

| Font | Author |
|---|---|
| [Inter](https://github.com/rsms/inter) | Copyright 2016 The Inter Project Authors |
| [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) | Copyright 2020 The JetBrains Mono Project Authors |
| [Silkscreen](https://github.com/googlefonts/silkscreen) | Copyright 2001 The Silkscreen Project Authors |

## Icons and pictures

| Work | Author | License |
|---|---|---|
| [Lucide](https://github.com/lucide-icons/lucide), in the icon picker and in `assets/icons` | Copyright (c) 2026 Lucide Icons and Contributors; parts from Feather, Copyright (c) 2013-2026 Cole Bemis | ISC, Feather parts MIT |
| `src/ui/public/icons.svg` | From the [Vite](https://github.com/vitejs/vite) starter template | MIT; it holds logos of Bluesky, Discord, GitHub and X, which belong to those companies |

## Code highlighting

[Shiki](https://github.com/shikijs/shiki) is MIT. The grammars that it colors code with come from other projects:

| Languages | Origin | License |
|---|---|---|
| C, C++, C#, CSS, diff, Docker, Go, HTML, INI, Java, JavaScript, JSON, JSX, Lua, Make, Markdown, PHP, Python, Ruby, Rust, shell, SQL, TSX, TypeScript, XML | [vscode](https://github.com/microsoft/vscode) and the projects it takes them from | MIT |
| GraphQL | [graphiql](https://github.com/graphql/graphiql) | MIT |
| Haml | [haml-vscode](https://github.com/karuna/haml-vscode) | MIT |
| Haskell | [language-haskell](https://github.com/octref/language-haskell) | BSD-3-Clause |
| Kotlin | [vscode-kotlin](https://github.com/fwcd/vscode-kotlin) | MIT |
| Nix | [vscode-nix-ide](https://github.com/nix-community/vscode-nix-ide) | MIT |
| Regular expressions in Python | [MagicPython](https://github.com/MagicStack/MagicPython) | MIT |
| Scala | [vscode-scala-syntax](https://github.com/scala/vscode-scala-syntax) | MIT |
| Swift | [swift-tmlanguage](https://github.com/jtbandes/swift-tmlanguage) | MIT |
| Zig | [vscode-zig](https://github.com/ziglang/vscode-zig) | MIT |
| TOML, YAML | [toml.tmbundle](https://github.com/textmate/toml.tmbundle), [yaml.tmbundle](https://github.com/textmate/yaml.tmbundle) | TextMate's own permissive license: "Permission to copy, use, modify, sell and distribute this software is granted." |
| GLSL, a part of C++ | [GLSL.tmbundle](https://github.com/polym0rph/GLSL.tmbundle) | **Unknown.** The project names no license. |

## Not shipped, fetched when you ask for it

| Work | License |
|---|---|
| [Distil-Whisper large-v3](https://huggingface.co/distil-whisper/distil-large-v3), the voice model | MIT |
| Sound packs from the [OpenPeon registry](https://github.com/PeonPing/registry) | Each pack has its own. Owlroom does not check them. |
| Themes, plugins and languages from [claudette-community](https://github.com/utensils/claudette-community) | Each one has its own; the app shows it. |

Programs that the app starts, such as `claude`, `codex`, `git` and `gh`, are not part of it. They have their own terms.

## Names

"Claude", "Claude Code" and "Anthropic" are trademarks of Anthropic, PBC. Owlroom is not made, endorsed or supported by Anthropic. Other product names belong to their owners.
