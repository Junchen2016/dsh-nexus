# Third-Party Notices

DSH Nexus is an **independent, unofficial desktop shell** for DeepSeek Harness (DSH).
This repository contains **only Nexus's own source code**. It does **not** bundle,
embed, mirror, or redistribute any part of DeepSeek Harness, its frontend build
artifacts, its runtime, or its binaries.

---

## Runtime dependency (not bundled)

| Component | License | Notes |
| --- | --- | --- |
| DeepSeek Harness (`@deepseek-ai/dsh*`) | **MIT** | Installed separately by the user. Nexus launches it as a child process and talks to it over loopback HTTP. |
| Node.js runtime | **MIT** | Provided by the user's DSH installation. |
| Microsoft Edge WebView2 Runtime | Microsoft proprietary (redistributable) | Provided by Windows. |

Nexus ships **no** copy of the above. If you redistribute a Nexus build, you are
distributing Nexus's own code only.

## Build-time crates (Cargo)

| Crate | License |
| --- | --- |
| `tauri` / `tauri-build` / `tauri-plugin-opener` | MIT OR Apache-2.0 |
| `serde` / `serde_json` | MIT OR Apache-2.0 |
| `tokio` | MIT |
| `reqwest` | MIT OR Apache-2.0 |
| `anyhow` | MIT OR Apache-2.0 |

Full license texts are available from crates.io for each crate, and are included
in the binary's build via `cargo metadata`.

## Trademarks

"DeepSeek", "DeepSeek Harness", and the DeepSeek logo are trademarks of their
respective owners. Nexus is **not affiliated with, endorsed by, or sponsored by**
DeepSeek. The name "DSH Nexus" is used descriptively to indicate compatibility,
not to imply official status.
