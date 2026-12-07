# calidad-base

Quality roadmap for Wardline after the architecture review: repo hygiene, a test
safety net for the frontend, then larger refactors. This session covers T1-T3.

## Specs

- S1 (point 5, hygiene): "Higiene: README real, renombrar `tauri-app` → `league-recorder`, mover los `.pt` a LFS/artefactos de release, unificar idioma de identificadores." Scope agreed in this session: real README; rename the npm package only (the Tauri `identifier` and Cargo crate stay, because changing them moves the app data folder and breaks the updater for existing users); `.pt` weights are already git-ignored and untracked (nothing to move); identifier-language unification is not done as a mass rename.
- S2 (point 2, tests): "Vitest + Testing Library. No intentes cubrir todo: empezá por la lógica pura que ya está separada (`src/core/*.ts`: `matchStats`, `moments`, `time`, `patterns`) ... Sumar `tsc` + tests al CI (hoy solo hay release)."
- S3 (order): "Mi orden sugerido: 5 → 2 → 3 → 1 → 4 → 6" — user: "me gusta el orden".

## Tasks

- T1 [S1] inline — README + npm package name. commit: pending
- T2 [S2] inline — Vitest setup + characterization tests for src/core pure logic. commit: pending
- T3 [S2] inline — CI workflow running tsc + vitest on push/PR (Risk: item 5). commit: pending
- T4 [S3] later — split god files (commands.rs, i18n.ts, index.css).
- T5 [S3] later — move ONNX inference from Python to Rust (`ort`).
- T6 [S3] later — trim features / real-match regression corpus.
- T7 [S3] later — release cadence + beta channel.

## Log

- L1 (user): "Vale arranca con lo que mencionaste, me gusta el orden, lo único que me pone a pensar es con qué modelo y qué esfuerzo para esas tareas?"
- L2: Discovery — `*.pt` already in `.gitignore` and not tracked; earlier claim that they were committed was wrong. Product name is "Wardline", identifier `com.alejandro.tauri-app`.
- L3: Working tree had the user's own uncommitted Tailwind changes (package.json, package-lock.json, vite.config.ts) — they are not part of these commits.
