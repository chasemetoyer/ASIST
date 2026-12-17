# A.S.I.S.T.'s fonts and their licenses

You chose the three families (2026-11-07) and approved their download the same day. All three are
under the SIL Open Font License 1.1, and are bundled locally: the app loads no network fonts.

| Family | Role | Package (pinned) | License here |
| --- | --- | --- | --- |
| Source Serif 4 | reading | `@fontsource-variable/source-serif-4` 5.3.1 | `Source-Serif-4-OFL.txt` |
| Inter | interface | `@fontsource-variable/inter` 5.3.0 | `Inter-OFL.txt` |
| JetBrains Mono | numbers, ids, code | `@fontsource-variable/jetbrains-mono` 5.3.0 | `JetBrains-Mono-OFL.txt` |

**Where they come from.** fontsource's repackaging (github.com/fontsource/font-files), from
registry.npmjs.org. The lockfile pins each tarball's integrity hash. These are not the foundries'
own release files.

**What reaches the app:** only the Latin and Latin-extended subsets of the weight axis, normal and
italic. That is 12 files, about 580 KB, declared in `ui/src/styles/fonts.css`. Vite bundles only
the files that file names.

**Source Serif 4's notice.** fontsource's copy of its license names "Google Inc." as the copyright
holder. The font is Adobe's, so the license kept here is Adobe's own text, from
github.com/adobe-fonts/source-serif (`LICENSE.md` on its release branch): "Copyright 2014 - 2023
Adobe (http://www.adobe.com/), with Reserved Font Name 'Source'." The two files' license bodies are
identical. Inter's and JetBrains Mono's licenses are the packages' own.

**KaTeX** (`katex` 0.19.1, MIT) was approved with these fonts. It ships its own fonts, which are
added with it when formulas are typeset.
