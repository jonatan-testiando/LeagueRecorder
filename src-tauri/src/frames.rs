//! Fotogramas crudos de un vídeo, descodificados por ffmpeg y leídos de su
//! salida estándar (`-f rawvideo`), sin Python ni OpenCV de por medio.
//!
//! Lo usan los lectores del vídeo que antes eran scripts de Python
//! ([`crate::oleadas`] el primero). Cada fotograma son `ancho * alto * 3`
//! bytes, fila a fila, en el orden de [`Pixel`].
//!
//! El ejecutable lo pone quien llama: en la app es el empaquetado
//! ([`crate::proc::ffmpeg`]). Si alguien quiere descodificar en la GPU
//! (`-hwaccel ...`), lo pasa en [`Peticion::entrada`]; aquí no se añade nada
//! por su cuenta, para que los argumentos sean exactamente los pedidos.

use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
use std::thread::JoinHandle;

/// Orden de los tres bytes de cada píxel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // `Rgb24` es para los lectores que vienen (barras, HUD).
pub enum Pixel {
    /// Azul, verde, rojo: el de OpenCV.
    Bgr24,
    Rgb24,
}

impl Pixel {
    fn nombre(self) -> &'static str {
        match self {
            Pixel::Bgr24 => "bgr24",
            Pixel::Rgb24 => "rgb24",
        }
    }
}

/// Qué descodificar y cómo. Los argumentos salen en este orden:
/// `-hide_banner -loglevel <loglevel> <entrada…> -i <video> [-vf <filtro>]
/// <salida…> -f rawvideo -pix_fmt <pixel> -`.
pub struct Peticion<'a> {
    pub video: &'a str,
    pub loglevel: &'a str,
    /// Opciones de entrada, antes de `-i` (`-skip_frame nokey`, `-ss`…).
    pub entrada: &'a [&'a str],
    /// La cadena de `-vf`. Tiene que dejar los fotogramas en `ancho × alto`.
    pub filtro: Option<&'a str>,
    /// Opciones de salida, tras el filtro (`-fps_mode passthrough`…).
    pub salida: &'a [&'a str],
    pub pixel: Pixel,
    pub ancho: usize,
    pub alto: usize,
}

/// Los argumentos de ffmpeg (sin el ejecutable) para una petición.
pub fn argumentos(p: &Peticion) -> Vec<String> {
    let mut v: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), p.loglevel.into()];
    v.extend(p.entrada.iter().map(|s| s.to_string()));
    v.push("-i".into());
    v.push(p.video.into());
    if let Some(f) = p.filtro {
        v.push("-vf".into());
        v.push(f.into());
    }
    v.extend(p.salida.iter().map(|s| s.to_string()));
    for s in ["-f", "rawvideo", "-pix_fmt", p.pixel.nombre(), "-"] {
        v.push(s.into());
    }
    v
}

/// Un ffmpeg en marcha que va dejando fotogramas.
///
/// Su salida la lee otro hilo, un fotograma por delante: mientras quien llama
/// procesa uno, ffmpeg ya está descodificando el siguiente en vez de esperar
/// con la tubería llena.
pub struct Lector {
    hijo: Option<Child>,
    /// Los fotogramas leídos, o el error que cortó la lectura. Cerrado al
    /// acabarse la salida.
    fotogramas: Option<Receiver<io::Result<Vec<u8>>>>,
    /// Los búferes ya usados vuelven al hilo lector, para no pedir memoria
    /// nueva en cada fotograma.
    usados: Option<Sender<Vec<u8>>>,
    lectura: Option<JoinHandle<()>>,
    errores: Option<JoinHandle<()>>,
    tam: usize,
}

/// Un fotograma entero de `salida` en `buf`. `false` si se acaba antes.
fn leer_entero(salida: &mut ChildStdout, buf: &mut [u8]) -> io::Result<bool> {
    let mut n = 0;
    while n < buf.len() {
        match salida.read(&mut buf[n..]) {
            Ok(0) => return Ok(false),
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

impl Lector {
    /// Lanza ffmpeg. Cada línea de su stderr (cortada en `\n`, sin él) va a
    /// `linea_err` desde otro hilo, que la lee mientras tanto para que ffmpeg
    /// no se quede bloqueado con la tubería llena.
    pub fn lanzar(
        ffmpeg: &str,
        p: &Peticion,
        mut linea_err: impl FnMut(&[u8]) + Send + 'static,
    ) -> io::Result<Lector> {
        let tam = p.ancho.checked_mul(p.alto).and_then(|n| n.checked_mul(3)).unwrap_or(0);
        if tam == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "fotograma vacío"));
        }
        let mut cmd = Command::new(ffmpeg);
        cmd.args(argumentos(p)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::proc::hide_console(&mut cmd);
        let mut hijo = cmd.spawn()?;
        // Uno en el canal y otro a medio leer: más adelanto no acelera nada
        // y gasta un fotograma de memoria cada uno.
        let (dar, fotogramas) = sync_channel::<io::Result<Vec<u8>>>(1);
        let (usados, recoger) = channel::<Vec<u8>>();
        let lectura = hijo.stdout.take().map(|mut salida| {
            std::thread::spawn(move || loop {
                let mut buf = recoger.try_recv().unwrap_or_default();
                buf.resize(tam, 0);
                let r = match leer_entero(&mut salida, &mut buf) {
                    Ok(true) => Ok(buf),
                    Ok(false) => break,
                    Err(e) => Err(e),
                };
                let fin = r.is_err();
                // Sin nadie al otro lado (`terminar`), se deja de leer: al
                // soltar la tubería, ffmpeg termina.
                if dar.send(r).is_err() || fin {
                    break;
                }
            })
        });
        let errores = hijo.stderr.take().map(|err| {
            std::thread::spawn(move || {
                let mut r = BufReader::new(err);
                let mut linea = Vec::new();
                loop {
                    linea.clear();
                    match r.read_until(b'\n', &mut linea) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if linea.last() == Some(&b'\n') {
                                linea.pop();
                            }
                            linea_err(&linea);
                        }
                    }
                }
            })
        });
        Ok(Lector { hijo: Some(hijo), fotogramas: Some(fotogramas), usados: Some(usados), lectura, errores, tam })
    }

    /// Bytes de un fotograma.
    #[allow(dead_code)]
    pub fn tam(&self) -> usize {
        self.tam
    }

    /// El PID de ffmpeg, para poder pararlo desde otro hilo (`taskkill`): al
    /// morir, [`Lector::siguiente`] deja de dar fotogramas.
    pub fn id(&self) -> Option<u32> {
        self.hijo.as_ref().map(|h| h.id())
    }

    /// El siguiente fotograma entero en `buf`. `false` cuando se acaba: lo
    /// que quede a medias al final no es un fotograma.
    pub fn siguiente(&mut self, buf: &mut Vec<u8>) -> io::Result<bool> {
        let Some(fotogramas) = self.fotogramas.as_ref() else { return Ok(false) };
        match fotogramas.recv() {
            Ok(Ok(mut nuevo)) => {
                std::mem::swap(buf, &mut nuevo);
                if nuevo.len() == self.tam {
                    if let Some(u) = &self.usados {
                        let _ = u.send(nuevo);
                    }
                }
                Ok(true)
            }
            Ok(Err(e)) => Err(e),
            // El hilo lector acabó: lo que quedara a medias no es un fotograma.
            Err(_) => Ok(false),
        }
    }

    /// Espera a que ffmpeg acabe y a que se haya leído todo su stderr.
    pub fn terminar(mut self) -> io::Result<ExitStatus> {
        // Sin nadie que recoja fotogramas, el hilo lector suelta la tubería
        // y un ffmpeg al que ya no se le leen termina en vez de quedarse
        // esperando.
        self.fotogramas = None;
        self.usados = None;
        let estado = self.hijo.take().expect("hijo").wait();
        for h in [self.lectura.take(), self.errores.take()].into_iter().flatten() {
            let _ = h.join();
        }
        estado
    }
}

/// Los fps de OpenCV (`avg_frame_rate`) en la salida de `ffmpeg -i ...`
/// (`-loglevel verbose`, con un fotograma descodificado). La cabecera los da
/// con dos decimales (`59.94 fps`); el grafo de filtros, como fracción
/// (`fr:60000/1001`), que se prefiere si es el mismo número.
pub(crate) fn fps_de_cabecera(texto: &str) -> Option<f64> {
    let cabecera = texto
        .lines()
        .find(|l| l.contains("Stream #") && l.contains("Video:"))
        .and_then(|l| l.split(',').find_map(|c| c.trim().strip_suffix(" fps")?.trim().parse::<f64>().ok()));
    let grafo = texto.lines().find_map(|l| {
        let resto = &l[l.find(" fr:")? + 4..];
        let (n, d) = resto.split_whitespace().next()?.split_once('/')?;
        let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
        (d > 0.0).then(|| n / d)
    });
    match (cabecera, grafo) {
        (Some(c), Some(g)) if (g - c).abs() < 0.006 => Some(g),
        (Some(c), _) => Some(c),
        (None, g) => g,
    }
}

pub(crate) fn fps_del_video(ffmpeg: &str, video: &str) -> Option<f64> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "verbose", "-i", video, "-map", "0:v:0", "-frames:v", "1", "-f", "null", "-"]);
    let out = crate::proc::hide_console(&mut cmd).stdin(Stdio::null()).output().ok()?;
    fps_de_cabecera(&String::from_utf8_lossy(&out.stderr))
}

/// Los fotogramas que ffmpeg dice haber descodificado del vídeo.
pub(crate) fn descodificados(linea: &str) -> Option<u64> {
    if !linea.contains("(video)") {
        return None;
    }
    let antes = &linea[..linea.find(" frames decoded")?];
    antes.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

impl Drop for Lector {
    fn drop(&mut self) {
        if let Some(mut hijo) = self.hijo.take() {
            let _ = hijo.kill();
            let _ = hijo.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argumentos_en_el_orden_de_ffmpeg() {
        let p = Peticion {
            video: "v.mp4",
            loglevel: "info",
            entrada: &["-skip_frame", "nokey"],
            filtro: Some("crop=4:2:0:0"),
            salida: &["-fps_mode", "passthrough"],
            pixel: Pixel::Bgr24,
            ancho: 4,
            alto: 2,
        };
        assert_eq!(
            argumentos(&p),
            [
                "-hide_banner", "-loglevel", "info", "-skip_frame", "nokey", "-i", "v.mp4", "-vf",
                "crop=4:2:0:0", "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "bgr24", "-"
            ]
        );
        let p = Peticion { filtro: None, entrada: &[], salida: &[], pixel: Pixel::Rgb24, ..p };
        assert_eq!(
            argumentos(&p),
            ["-hide_banner", "-loglevel", "info", "-i", "v.mp4", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
        );
    }

    #[test]
    fn un_fotograma_vacio_no_se_lanza() {
        let p = Peticion {
            video: "v.mp4",
            loglevel: "info",
            entrada: &[],
            filtro: None,
            salida: &[],
            pixel: Pixel::Bgr24,
            ancho: 0,
            alto: 10,
        };
        assert!(Lector::lanzar("no-existe-ffmpeg", &p, |_| {}).is_err());
    }
}
