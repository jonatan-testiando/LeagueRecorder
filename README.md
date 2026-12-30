# Wardline

App de escritorio para Windows que **graba cada partida de League of Legends** sin
coste perceptible y después la convierte en un **coach medido**: cruza el vídeo con
los datos de Riot para decir qué cuesta partidas y qué practicar.

Producto y público: ver [`PRODUCT.md`](PRODUCT.md).

## Arquitectura

| Pieza | Dónde | Qué hace |
| --- | --- | --- |
| Interfaz | `src/` (React 19 + TypeScript, Vite) | Pantallas por feature en `src/features/*`; lógica compartida en `src/core/*`. Habla con Rust solo a través de `src/core/tauri-ipc.ts`. |
| Núcleo | `src-tauri/src/` (Rust, Tauri 2) | Detección del cliente (`lcu.rs`, `riot_live_api.rs`), grabación (`recorder.rs`, `obs_client.rs`, `recuperacion.rs`), motores de análisis (`pressure`, `gank`, `winprob`, `clics`, `coach`…), biblioteca (`storage.rs` + índice SQLite en `indice.rs`). |
| Grabador | `leaguerec-obs/` (C++ sobre libobs) | Servidor headless que captura por GPU con NVENC/AMF/QSV; Rust lo controla por named pipe. Ver su [README](leaguerec-obs/README.md). |
| Visión por computador | `src-tauri/src/` (Rust) | Lectura del vídeo (minimapa, cursor, barras, oleadas, cámara, HUD): `frames.rs` lee fotogramas de ffmpeg, `cv.rs` reproduce las operaciones de OpenCV que hacen falta y `onnx.rs` ejecuta los modelos de `models/` con ONNX Runtime (`bin/onnxruntime.dll`, de `scripts/fetch-onnxruntime.ps1`); cada lectura vive en su módulo (`minimap.rs`, `yolo.rs`, `barras.rs`, `oleadas.rs`, `camera_snaps.rs`, `hud.rs`). `python_scripts/` queda solo para entrenar modelos, generar datasets y los tests de paridad opcionales (`LR_PYTHON`). |
| Proxy de Riot | `server/riot-proxy/` (Cloudflare Worker) | Guarda la clave de Riot del lado del servidor. Ver su [README](server/riot-proxy/README.md). |

## Desarrollo

Requisitos: Windows, Node 20+, Rust estable (MSVC) y, para el grabador, Visual
Studio Build Tools 2022 con C++.

```powershell
npm install

# Binarios pesados que no van en git (una vez):
./scripts/fetch-ffmpeg.ps1                    # -> src-tauri/bin/ffmpeg.exe
./scripts/fetch-onnxruntime.ps1               # -> src-tauri/bin/onnxruntime.dll y el complemento de la gráfica
./leaguerec-obs/scripts/build-obs.ps1         # compila OBS (30-60 min la primera vez)
./leaguerec-obs/scripts/build-server.ps1
./leaguerec-obs/scripts/assemble-runtime.ps1  # -> src-tauri/obs-runtime/

npm run tauri dev
```

`./python_scripts/setup_runtime.ps1` (-> `src-tauri/python-runtime/`) ya no hace
falta para la app: solo para entrenar modelos, generar datasets y los tests de
paridad con los scripts de Python, que se activan con `LR_PYTHON`.

## Comprobaciones

```powershell
npm test                          # tests de la interfaz (Vitest)
npx tsc --noEmit                  # tipos
cd src-tauri; cargo test          # tests del núcleo
```

## Releases

Un tag `v*` dispara `.github/workflows/release.yml`, que descarga FFmpeg y ONNX
Runtime, compila el grabador, firma el instalador y publica `latest.json` para el
actualizador. La versión vive en `package.json` y `src-tauri/tauri.conf.json`.

> El `identifier` de Tauri (`com.alejandro.tauri-app`) y el nombre del crate de
> Cargo conservan el nombre de la plantilla a propósito: cambiarlos movería la
> carpeta de datos de los usuarios y rompería el actualizador.
