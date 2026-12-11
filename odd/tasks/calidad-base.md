# calidad-base

Quality roadmap for Wardline after the architecture review: repo hygiene, a test
safety net for the frontend, then larger refactors. This session covers T1-T3.

## Specs

- S1 (point 5, hygiene): "Higiene: README real, renombrar `tauri-app` → `league-recorder`, mover los `.pt` a LFS/artefactos de release, unificar idioma de identificadores." Scope agreed in this session: real README; rename the npm package only (the Tauri `identifier` and Cargo crate stay, because changing them moves the app data folder and breaks the updater for existing users); `.pt` weights are already git-ignored and untracked (nothing to move); identifier-language unification is not done as a mass rename.
- S2 (point 2, tests): "Vitest + Testing Library. No intentes cubrir todo: empezá por la lógica pura que ya está separada (`src/core/*.ts`: `matchStats`, `moments`, `time`, `patterns`) ... Sumar `tsc` + tests al CI (hoy solo hay release)."
- S4 (point 3, commands.rs): "`commands.rs` → `commands/{recording,library,coach,lcu,...}.rs`, siguiendo las features del frontend." Agreed shape: `git mv src-tauri/src/commands.rs src-tauri/src/commands/mod.rs`, then move code verbatim into submodules by area; `mod.rs` re-exports them (`pub use x::*`) so every existing `crate::commands::X` path, the `use commands::{...}` in lib.rs and `generate_handler!` keep compiling unchanged. No command renamed, no signature or behavior change; only visibility (`pub(super)`/`pub(crate)`) and imports may change. `cargo check` and `cargo test` pass with the same test count as before.
- S5 (point 3, i18n.ts): "`i18n.ts` → un JSON por idioma y por feature". Agreed shape: split the ES dictionary into files under `src/core/i18n/` by its existing sections, merged synchronously in the original order (no lazy loading: that would change behavior). `src/core/i18n.ts` keeps its exact public exports so no importer changes. The merged dictionary is identical (same keys, values and override order) to the one before.
- S6 (point 3, index.css): "`index.css` → que cada feature tenga su CSS". Agreed shape: split `src/index.css` by its section banners into `src/styles/*.css`; `index.css` becomes the ordered `@import` list so the cascade order is unchanged. The built CSS (`npx vite build`) is identical before and after.
- S7 (point 1, T5 pilot): "Pasar la inferencia de los `.onnx` a Rust con el crate `ort` ... Se puede migrar script por script (`barras.py`, `camera_snaps.py`, minimapa…), dejando cada uno detrás de la misma interfaz Rust. Así nunca se rompe todo a la vez." Pilot agreed from the explorer map: port `python_scripts/oleadas.py` to Rust (raw-frame ffmpeg reader + color masks + connected components), same JSON output, proven by a parity test against the Python script on the same input.
- S8 (T5 full): user chose "Todo, hasta sacar Python del instalador": port barras, hud_vida, minimap_positions (ort), camera_snaps, yolo_backend, analyzer; then drop python-runtime from tauri.conf.json and release.yml. Each port proven by byte-identical JSON vs the Python script on the same input, like the T5a pilot — EXCEPT where Python's own output depends on the machine (float BLAS/argsort ties, e.g. hud_vida icon scores): there parity means identical decisions (same readings, same effects with the same names when the best score is unique) and scores within 1e-4; do not emulate OpenBLAS/NumPy internals. PNG decoding uses the `png` crate already present in Cargo.lock via Tauri (no new download), not a hand-written decoder.
- S9 (T6): user chose "Agregar telemetría opcional" — anonymous screen-open counter, with the user's consent, to decide which features to trim.
- S10 (T7): user chose "Releases semanales + canal beta".
- S11 (ONNX in Rust): user chose "ort con onnxruntime.dll empaquetada": pin an official Microsoft ONNX Runtime release, verify its SHA256 in CI (like FFmpeg), ship the DLL next to the .exe; `ort` loads it dynamically (no build-time download from third-party CDNs).
- S3 (order): "Mi orden sugerido: 5 → 2 → 3 → 1 → 4 → 6" — user: "me gusta el orden".

## Tasks

- T1 [S1] inline — README + npm package name. commit: 2f0bf68
- T2 [S2] inline — Vitest setup + characterization tests for src/core pure logic (33 tests: roles, lanes, time, matchStats, benchmarkFormat). commit: 7157caf
- T3 [S2] inline — CI workflow running tsc + vitest on push/PR (Risk: item 5). commit: see git log (ci: workflow)
- T4a [S4] worker — split commands.rs (cargo test lib 396 passed before/after). commit: refactor(commands)
- T4b [S5] worker — split i18n.ts (2554 entries byte-identical; tools/i18n_huecos.py adapted). commit: 3a285fa
- T4c [S6] worker — split index.css (17 built CSS files byte-identical). commit: 4a5b0ce
- T5a [S7] worker — pilot: oleadas.py → Rust; JSON byte-identical to Python on 2 synthetic videos, HSV identical to OpenCV on all 16.7M colors, cargo test 406 passed. commit: feat(oleadas)
- T5b [S8] worker — barras.py → Rust; shared OpenCV-exact helpers moved to src-tauri/src/cv.rs; JSON byte-identical on 4 videos; cargo test 415 passed. Release speed: Rust 12.5 s vs Python 9.7 s on 130 frames 1440p (slower). commit: feat(barras)
- T5p [S8] worker — speed: barras 1.7 s vs Python 9.6 s (testsrc2) and 5.0 vs 24.2 s (realistic ffv1), oleadas 4.2 vs 5.1 s; JSON cmp-identical; adds threads (reader thread + scoped threads), Risk: item 4. commit: perf(cv)
- T5c [S8] worker+parent — hud_vida.py → Rust; png crate (0.17.16, already in lock via Tauri) instead of hand-written decoder; f64 dot instead of OpenBLAS emulation; verify: JSON byte-identical on 7 videos + 5 edge cases, scores within 7e-7, Rust faster (7.6 vs 8.0 s, 0.62 vs 0.92 s); cargo test 431 passed. Risk: item 5 (new direct dependency, locked version). commit: feat(hud)
- T5d [S11] worker — ort =2.0.0-rc.15 (load-dynamic, api-30) + onnxruntime-win-x64-1.30.0 (SHA256 C6BA983B…0BA949) via scripts/fetch-onnxruntime.ps1; release.yml step; tauri.conf.json resource; src-tauri/src/onnx.rs; both models bit-identical to Python onnxruntime; cargo test 433 passed. Risk: item 5. commit: build(onnx)
- T5e [S8,S11] worker — minimap_positions.py → Rust via ort; JSON byte-identical on 5 runs (1440p, 1080p, custom rect, AV1, resume); Rust 5.7 s vs Python 6.9 s; dropped ultralytics/CUDA dev paths; cargo test 448 passed. Risk: item 4 (cancel flag + ffmpeg kill across threads). commit: feat(minimapa)
- T5f [S8] workers+parent — camera_snaps.py → Rust; FFT+phaseCorrelate in 9d3ae3a; port: JSON byte-identical (compact) on 8 runs, same still frames, Rust 2.9 s vs Python 4.1 s; removed minimap::pasar_rect (Python-only env plumbing); cargo test 470 passed. commit: feat(camara)
- T5g-1 [S8,S11] worker — yolo_backend.py model stage in src-tauri/src/yolo.rs; tensors bit-identical, detections identical (150 + 139) vs Python; per batch 0.26 vs 0.28 s; cargo test 475 passed. commit: feat(yolo)
- T5g-2 [S8] worker — yolo_backend.py video loop + clicks in yolo.rs, wired into process_vod (Rust when model + DLL found; analyzer.py fallback kept until T5h); GPU dev path removed; JSON byte-identical on 4 runs; Rust 3-8% faster; cargo test 483 passed. Risk: item 4 (batch reader thread, cancel_vod flag). commit: feat(yolo) video
- T5h [S8] worker+parent — analyzer.py fallback dropped (missing model/DLL now a clear error); python-runtime, python_scripts and assets/cursors removed from tauri.conf.json; Python step removed from release.yml; README updated; lost-cancel window closed in process_vod and camera_snaps; cargo test 483 passed. Risk: item 5 (installer contents, release workflow). commit: build(python)
- T5 [S8] later — remaining scripts: barras, hud_vida, minimap_positions (ort), camera_snaps, yolo_backend, analyzer. Explorer estimate 4-7 weeks total; Python can only leave the installer once all are ported.
- T6 [S3] later — trim features / real-match regression corpus.
- T7 [S3] later — release cadence + beta channel.

## Log

- L1 (user): "Vale arranca con lo que mencionaste, me gusta el orden, lo único que me pone a pensar es con qué modelo y qué esfuerzo para esas tareas?"
- L2: Discovery — `*.pt` already in `.gitignore` and not tracked; earlier claim that they were committed was wrong. Product name is "Wardline", identifier `com.alejandro.tauri-app`.
- L4: T2 tests characterize existing behavior (no behavior change, so no RED phase); a mutation check (floor→round in time.ts) made them fail, proving they bite. Slice boundary: T1+T2 = ~404 authored lines; T3 starts a new slice.
- L5 (user): "Sí, tú dale, sigue con todo"
- L6: T3 native review blocked: no model configured for review-risk/review-resilience (user's global config). Independent verify passed.
- L3: Working tree had the user's own uncommitted Tailwind changes (package.json, package-lock.json, vite.config.ts) — they are not part of these commits.
- L7: First pilot worker crashed (Windows 0xC0000409, infra) after writing the port; a second worker reviewed and proved it without changes.
- L8 (user): Python → Rust: "Todo, hasta sacar Python del instalador"; features: "Agregar telemetría opcional"; releases: "Releases semanales + canal beta".
- L9: T5p verify (independent, item 4): no blockers; native review due but blocked by the same reviewer-model config as T3.
- L10: T5c first pass reproduced OpenBLAS/AVX2 arithmetic and a hand-written PNG+inflate decoder to get bit parity (+1300 lines in cv.rs). Parent judged it unmaintainable and CPU-specific; spec S8 amended (tolerance parity, `png` crate from the existing lock).
- L11 (user): ONNX: "ort con onnxruntime.dll empaquetada".
- L12: T5d verify: no blockers; parent confirmed the pinned SHA256 against the real GitHub download (fetch-onnxruntime.ps1 -Force: SHA256 OK). Native review due, blocked by reviewer config.
- L13: T5e verify: no blockers; advisories A1 (stale ffmpeg PID could be taskkilled after exit) and A2 (panic leaves match stuck in en_curso) fixed inline by the parent; cargo test 448 passed. Native review due, blocked by reviewer config.
- L14: T5f camera_snaps worker crashed (0xC0000409, 3rd time) early; split into T5f-1 (FFT + phaseCorrelate in cv.rs: shift within 4.5e-5 px and response within 2.4e-6 of cv2 on 24 cases; Hann bit-exact; 455 tests) and T5f-2 (camera_snaps.rs port).
- L15: T5f-2 worker hit a provider rate limit, the relaunch crashed (0xC0000409, 4th) after fixing its tests; parity proven by gentle-ai-verify.
- L16: Decision (technical, parent): analyzer.py (classic template matching) is only the fallback when the Python runtime/script/model is missing; once YOLO runs in Rust with bundled model + onnxruntime.dll that fallback is pointless, so it is dropped instead of ported. Missing DLL/model surfaces an error.
- L17: T5g-2 verify: no blockers; advisories (stop-check doc says per frame but is per batch; lost-cancel window between is_running.swap and the flag reset, pre-existing) folded into T5h.
