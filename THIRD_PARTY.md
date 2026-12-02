# Third-party components / Componentes de terceros

nia_ is built using third-party software with independent licenses. The project's MPL-2.0 applies to nia_-owned source code, **not** to unrelated third-party works.

| Component | Role | Licensing note |
| --- | --- | --- |
| Rust crates (`portable-pty`, `vt100`, `rusqlite`, `zip`, etc.) | Terminal, storage and recovery | Check each crate's license and Cargo.lock before distribution. |
| Vendored `vt100` 0.18.1 | Terminal parser with CBT/DECAWM fixes | MIT; see [license](vendor/vt100/LICENSE) and [patch details](vendor/vt100/NIA-PATCH.md). Its license is included in the app bundle. / MIT; licencia incluida en la aplicación. |
| Vendored `vte` 0.15.0 | Streaming UTF-8 byte-consumption fix | MIT or Apache-2.0; distributed under MIT, see [license](vendor/vte/LICENSE-MIT) and [patch details](vendor/vte/NIA-PATCH.md). MIT license included in the app bundle. / Licencia MIT incluida en la aplicación. |
| Apple SwiftUI, AppKit, Metal, CoreText | macOS UI and rendering | Provided by Apple subject to Apple's SDK/platform terms. |
| `llama.cpp` | Optional local model runner | Independently licensed; include upstream copyright notices when redistributing its binaries. |
| `sahellx/kitty-bash-llm` | Optional downloaded GGUF model | The model is downloaded separately; verify model card, weights, and license prior to redistributing. |
| `restic` | Backup utility installed separately | Governed by restic's own license. |
| OpenAI, Anthropic, Gemini, OpenRouter and compatible services | Optional remote AI | Subject to provider terms and privacy policies, not bundled software licenses. |

**Release checklist / Antes de publicar:** run `cargo license` or equivalent dependency-license analysis, inspect the exact pinned revisions, preserve notices in the distributable, and obtain rights for any contributed assets. Source code is not a blanket license for fonts, trademarks, or model weights.
