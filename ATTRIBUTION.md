# Attribution

Code, assets and test fixtures in this repository that are not Feuillet's own original work, where they come
from, and under which licence. Dependencies pulled by Cargo are not listed here: their licences are in their
own packages.

## Assets

| File | What | Source | Licence |
|---|---|---|---|
| `crates/gui/assets/icon-*.png`, `feuillet.ico` | App icon (a kitten under a leaf, engraving style), resized from the 1254 px original | Generated with an AI image tool for the project owner, December 2026 | GPL-3.0-or-later, as the rest of Feuillet |
| `crates/gui/assets/fonts/Inter.ttf` | The interface's font. Version 4.001. Unmodified, copyright 2020 The Inter Project Authors | [google/fonts](https://github.com/google/fonts/tree/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl/inter), `ofl/inter` at commit `ba5b6e5`; SHA-256 `29160a80ff49ddcab2c97711247e08b1fab27a484a329ce8b813d820dc559031` | SIL Open Font License 1.1 (`crates/gui/assets/fonts/Inter-OFL.txt`) |
| `crates/gui/assets/fonts/SourceSerif4.ttf`, `SourceSerif4-Italic.ttf` | The page's font. Version 4.004. Unmodified, copyright 2014 The Source Serif 4 Project Authors | [google/fonts](https://github.com/google/fonts/tree/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl/sourceserif4), `ofl/sourceserif4` at commit `ba5b6e5`; SHA-256 `97b2d4da6e3cb494b5a1e66ae176914d852ccabef49e0c02c0df25f3e39aca0b` and `15fbc7e4679489a501998c3669272637a6646388ef7e4bd77eebb5bf967a1f42` | SIL Open Font License 1.1 (`crates/gui/assets/fonts/SourceSerif4-OFL.txt`) |
| `crates/math/assets/LibertinusMath-Regular.otf` | The font formulas are set in, on screen and in PDF files. Version 7.051, unmodified, copyright 2012-2024 The Libertinus Project Authors | [alerque/libertinus](https://github.com/alerque/libertinus/releases/tag/v7.051), release 7.051 (`static/OTF/` of the zip; SHA-256 `ded714b0d3808af527438ed7a85f16933133f66a12104c4a83db4cc248888011`) | SIL Open Font License 1.1 (`crates/math/assets/LibertinusMath-OFL.txt`); the reserved names "Linux Libertine", "Biolinum" and "STIX Fonts" are not used |
| `docs/sample/`, `docs/screenshot.png` | The sample library, with invented figures, and a picture of Feuillet showing it | Made for Feuillet, except the article below | GPL-3.0-or-later |
| `website/static/fonts/*.woff2` | The fonts of the website: Inter, Source Serif 4 (roman and italic) and Libertinus Math, from the files above, reduced to the characters (and, for the first two, the weights 400–700) it needs and converted to WOFF2 | As above | SIL Open Font License 1.1 (the `*-OFL.txt` files beside them) |
| `website/assets/shots/`, `website/static/icon-64.png` | Pictures and films of Feuillet, made by `crates/gui/examples/site_shots.rs` (`terminal.webp`: from the sample manual), and the app icon | Made for Feuillet | GPL-3.0-or-later |
| `website/layouts/_partials/github.html` | The GitHub mark, beside the link to the source code on the website. Copyright (c) 2023 GitHub Inc.; the mark is a trademark of GitHub | [primer/octicons](https://github.com/primer/octicons/blob/v19.8.0/icons/mark-github-16.svg), `icons/mark-github-16.svg` of v19.8.0 | MIT (its text is in the file) |
| `docs/sample/The probable error of a mean.md`, `docs/sample/attachments/student-diagram-*.png` | A transcription of "Student" (William Sealy Gosset, 1876–1937), *The Probable Error of a Mean*, Biometrika 6(1), 1908, pp. 1–25, and its four diagrams, cropped from the scan | [Zenodo record 1449458](https://zenodo.org/records/1449458), `article.pdf`, SHA-256 `744c31c20fd07cf2bf3527b33105cafcaf86ebb513d3f02962284a666358ab2a` | Public domain (the scan is marked CC0 1.0) |

## Code

| File | What | Source | Licence |
|---|---|---|---|
| `crates/gui/src/update.rs` | The check for a newer version: its states, the version comparison, the check in a thread. Reshaped for Feuillet, without the installer | [craft-libs](https://github.com/storytold/craft-libs/tree/c7f3ca30aba60683533097983e3a3a18eace6348/crates/update), `crates/update/src/` (`lib.rs`, `release.rs`, `updater.rs`, `version.rs`) at commit `c7f3ca3`. Copyright (c) 2026 ArtCraft Team and the craft-libs contributors | MIT, below |

```text
MIT License

Copyright (c) 2026 ArtCraft Team and the craft-libs contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
