//! Inferencia de los modelos `.onnx` de la app (minimapa, cursor) desde Rust.
//!
//! `ort` va con `load-dynamic`: no enlaza ni descarga ONNX Runtime al compilar,
//! sino que carga en tiempo de ejecución la `onnxruntime.dll` oficial de
//! Microsoft que trae `scripts/fetch-onnxruntime.ps1` (versión y SHA256 fijados)
//! y que se empaqueta en `bin/` como el ffmpeg.
//!
//! Si la DLL no está, todo devuelve `Err` con el motivo: nunca un pánico. Ojo con
//! eso al ampliar este módulo: cualquier función de `ort` llamada antes de que
//! [`iniciar`] haya ido bien intenta cargar la DLL por su cuenta y, si falla,
//! entra en pánico. Por eso [`cargar`] comprueba antes el entorno.
//!
//! Lo usa [`crate::minimap`] (el detector de iconos del minimapa); lo usará
//! también el port de yolo_backend.py.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::TensorRef;

/// Ruta de la DLL relativa a los recursos, igual que `bin/ffmpeg.exe`.
const DLL_REL: &str = "bin/onnxruntime.dll";

/// El complemento de Microsoft que ejecuta los modelos en la gráfica, sea de la
/// marca que sea (Direct3D 12). Va junto a `onnxruntime.dll`; si no está o no
/// hay gráfica que valga, todo sigue por el procesador.
const DLL_GPU: &str = "onnxruntime_providers_webgpu.dll";
const PROVEEDOR_GPU: &str = "WebGpuExecutionProvider";

/// El entorno de ONNX Runtime. Solo puede haber uno por proceso, así que la
/// primera carga que llega a la DLL fija el resultado (bueno o malo).
static ENTORNO: OnceLock<Result<Environment, String>> = OnceLock::new();

/// Dónde está [`DLL_GPU`], y si ya se registró en el entorno (una vez basta).
static COMPLEMENTO: OnceLock<PathBuf> = OnceLock::new();
static REGISTRO: OnceLock<Result<(), String>> = OnceLock::new();

/// Ruta de la DLL empaquetada: el directorio de recursos en producción (junto
/// al .exe), `src-tauri/bin/onnxruntime.dll` en `tauri dev`.
pub fn dll(app: &tauri::AppHandle) -> Option<PathBuf> {
    crate::cv_analyzer::resolve_resource(app, DLL_REL)
}

/// Inicia ONNX Runtime con la DLL empaquetada de la app.
pub fn iniciar_app(app: &tauri::AppHandle) -> Result<(), String> {
    match dll(app) {
        Some(p) => iniciar(&p),
        None => Err(format!("No se encuentra {DLL_REL}: falta ONNX Runtime en la instalación")),
    }
}

/// Carga la DLL de `ruta` e inicia el entorno una sola vez. Si la DLL no existe
/// devuelve `Err` sin fijar nada, para que un intento posterior con la ruta
/// buena funcione.
pub fn iniciar(ruta: &Path) -> Result<(), String> {
    if ENTORNO.get().is_none() && !ruta.is_file() {
        return Err(format!("No existe {}: falta ONNX Runtime", ruta.display()));
    }
    let r = ENTORNO.get_or_init(|| {
        ort::init_from(ruta)
            .map_err(|e| format!("No se pudo cargar ONNX Runtime: {e}"))?
            .with_name("wardline")
            // Sin la telemetría ETW de ONNX Runtime: la app no manda nada sin permiso.
            .with_telemetry(false)
            .build()
            .map_err(|e| format!("No se pudo iniciar ONNX Runtime: {e}"))
            .inspect(|_| {
                let _ = COMPLEMENTO.set(ruta.with_file_name(DLL_GPU));
            })
    });
    r.as_ref().map(|_| ()).map_err(Clone::clone)
}

fn entorno() -> Result<&'static Environment, String> {
    match ENTORNO.get() {
        Some(Ok(e)) => Ok(e),
        Some(Err(e)) => Err(e.clone()),
        None => Err("ONNX Runtime no está iniciado".to_string()),
    }
}

/// Un modelo cargado, listo para ejecutar.
pub struct Modelo {
    sesion: Session,
}

/// Carga el modelo `.onnx` de `ruta`. Requiere [`iniciar`] antes.
pub fn cargar(ruta: &Path) -> Result<Modelo, String> {
    cargar_con_hilos(ruta, None)
}

/// [`cargar`] con los hilos de cada operación fijados, para tener varias
/// sesiones a la vez sin que se pisen; por eso tampoco esperan girando, que
/// quita procesador a las demás. `None`: los que elija ONNX Runtime.
pub fn cargar_con_hilos(ruta: &Path, hilos: Option<usize>) -> Result<Modelo, String> {
    let env = entorno()?;
    let sesion = Session::builder(env)
        .and_then(|b| match hilos {
            Some(n) => Ok(b.with_intra_threads(n)?.with_intra_op_spinning(false)?),
            None => Ok(b),
        })
        .and_then(|mut b| b.commit_from_file(ruta))
        .map_err(|e| format!("No se pudo cargar el modelo {}: {e}", ruta.display()))?;
    Ok(Modelo { sesion })
}

/// [`cargar`] en la gráfica. `Err` si no hay complemento, no hay gráfica o no
/// puede con el modelo: quien llama sigue con [`cargar`]. El complemento se
/// carga aquí y no en [`iniciar`]: lo que va por el procesador no lo necesita.
pub fn cargar_en_gpu(ruta: &Path) -> Result<Modelo, String> {
    let env = entorno()?;
    REGISTRO
        .get_or_init(|| {
            let dll = COMPLEMENTO.get().filter(|p| p.is_file()).ok_or(format!("Falta {DLL_GPU}"))?;
            env.register_ep_library("webgpu", dll).map_err(|e| format!("No se pudo cargar {DLL_GPU}: {e}"))
        })
        .clone()?;
    let gpu = env
        .devices()
        .find(|d| {
            d.ep().is_ok_and(|e| e == PROVEEDOR_GPU) && d.hardware_device().ty() == ort::memory::DeviceType::GPU
        })
        .ok_or("No hay gráfica para los modelos")?;
    let sesion = Session::builder(env)
        .and_then(|b| Ok(b.with_devices([gpu], None)?))
        .and_then(|mut b| b.commit_from_file(ruta))
        .map_err(|e| format!("No se pudo cargar el modelo {} en la gráfica: {e}", ruta.display()))?;
    Ok(Modelo { sesion })
}

/// Una salida del modelo: dimensiones y datos en orden de filas.
pub type Tensor = (Vec<usize>, Vec<f32>);

impl Modelo {
    /// Ejecuta el modelo con un único tensor f32 de entrada (`forma` y sus
    /// datos en orden de filas) y devuelve sus salidas en el orden del modelo.
    pub fn ejecutar(&mut self, forma: &[usize], datos: &[f32]) -> Result<Vec<Tensor>, String> {
        let entrada = TensorRef::from_array_view((forma, datos)).map_err(|e| format!("Entrada no válida: {e}"))?;
        let salidas = self
            .sesion
            .run(ort::inputs![entrada])
            .map_err(|e| format!("Falló la inferencia: {e}"))?;
        salidas
            .iter()
            .map(|(nombre, v)| {
                let (s, d) = v
                    .try_extract_tensor::<f32>()
                    .map_err(|e| format!("La salida {nombre} no es un tensor f32: {e}"))?;
                Ok((s.iter().map(|&x| x as usize).collect(), d.to_vec()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_dll_devuelve_error() {
        let r = iniciar(Path::new("no/existe/onnxruntime.dll"));
        assert!(r.unwrap_err().contains("falta ONNX Runtime"));
    }

    /// Entrada pseudoaleatoria reproducible en Python: LCG de 32 bits y los 24
    /// bits altos como fracción de 2^24 (exacta en f32).
    fn entrada(n: usize) -> Vec<f32> {
        let mut s: u32 = 12345;
        (0..n)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (s >> 8) as f32 / 16_777_216.0
            })
            .collect()
    }

    /// Ejecuta los dos modelos de la app con ort y con el onnxruntime de Python
    /// sobre la misma entrada y compara las salidas. Pide `LR_ONNX_DLL` (la DLL)
    /// y `LR_PYTHON` (un python con onnxruntime y numpy).
    #[test]
    fn modelos_igual_que_python() {
        let (Ok(dll), Ok(python)) = (std::env::var("LR_ONNX_DLL"), std::env::var("LR_PYTHON")) else {
            return;
        };
        iniciar(Path::new(&dll)).unwrap();
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let tmp = std::env::temp_dir().join(format!("lr_onnx_{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        for (nombre, forma) in [
            ("minimap_icons.onnx", [1usize, 3, 416, 416]),
            ("cursor_multi_fp32.onnx", [1, 3, 544, 960]),
        ] {
            let modelo = raiz.join("models").join(nombre);
            let datos = entrada(forma.iter().product());
            let salidas = cargar(&modelo).unwrap().ejecutar(&forma, &datos).unwrap();

            let ent = tmp.join("entrada.bin");
            let sal = tmp.join("salida.bin");
            std::fs::write(&ent, datos.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
            let script = "import sys, numpy as np, onnxruntime as o\n\
                s = o.InferenceSession(sys.argv[1], providers=['CPUExecutionProvider'])\n\
                x = np.fromfile(sys.argv[2], '<f4').reshape([int(d) for d in sys.argv[4].split(',')])\n\
                y = s.run(None, {s.get_inputs()[0].name: x})[0]\n\
                print(','.join(map(str, y.shape)))\n\
                y.astype('<f4').tofile(sys.argv[3])\n";
            let forma_txt = forma.map(|d| d.to_string()).join(",");
            let out = std::process::Command::new(&python)
                .args(["-c", script])
                .arg(&modelo)
                .arg(&ent)
                .arg(&sal)
                .arg(&forma_txt)
                .output()
                .unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let forma_py: Vec<usize> = String::from_utf8_lossy(&out.stdout)
                .trim()
                .split(',')
                .map(|d| d.parse().unwrap())
                .collect();
            let py: Vec<f32> = std::fs::read(&sal)
                .unwrap()
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect();

            assert_eq!(salidas.len(), 1);
            let (forma_rs, rs) = &salidas[0];
            assert_eq!(forma_rs, &forma_py);
            assert_eq!(rs.len(), py.len());
            let dif = rs.iter().zip(&py).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
            println!("{nombre}: forma {forma_rs:?}, max |rust - python| = {dif:e}");
            assert!(dif < 1e-4, "{nombre}: {dif}");
        }
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
