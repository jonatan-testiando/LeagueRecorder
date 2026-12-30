//! Fotogramas crudos de un vídeo, descodificados por ffmpeg y leídos de su
//! salida estándar (`-f rawvideo`), sin Python ni OpenCV de por medio.
//!
//! Lo usan los lectores del vídeo que antes eran scripts de Python
//! ([`crate::oleadas`] el primero). Cada fotograma son `ancho * alto * 3`
//! bytes, fila a fila, en el orden de [`Pixel`].
//!
//! El ejecutable lo pone quien llama: en la app es el empaquetado
//! ([`crate::proc::ffmpeg`]). Para descodificar en la GPU está [`Descodificacion`],
//! que da lo que va en [`Peticion::entrada`] y en el filtro; aquí no se añade
//! nada por su cuenta, para que los argumentos sean exactamente los pedidos.
//!
//! [`Lector::lanzar_dos`] saca dos lecturas distintas de una sola
//! descodificación, que es lo que cuesta.

use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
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

/// Fotogramas que se leen por adelantado si no se pide otra cosa: uno en la
/// cola y otro a medio leer. Más no acelera nada si quien llama va a la par, y
/// gasta un fotograma de memoria cada uno.
const COLA: usize = 1;

/// Dónde se descodifica un vídeo.
///
/// Con `-hwaccel d3d11va` a secas, la GPU descodifica pero ffmpeg baja a la
/// memoria **todos** los fotogramas (60 por segundo) y sólo después el filtro
/// tira los que sobran. Con `-hwaccel_output_format` se quedan en la gráfica:
/// `fps` o `select` eligen allí y sólo se bajan los elegidos. Medido en un AV1
/// 1440p60 a 2 fps: 6,0 s por cada 40 s de vídeo frente a 2,5 s, con los
/// mismos bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Descodificacion {
    Cpu,
    /// D3D11: vale con cualquier marca de gráfica.
    Gpu,
}

/// Cómo se bajan de la gráfica los fotogramas elegidos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bajada {
    /// Tal cual los deja la gráfica: los mismos bytes que daba `-hwaccel
    /// d3d11va` sin formato de salida.
    Nv12,
    /// Los mismos bytes que descodificando por CPU: la conversión a BGR parte
    /// del formato del vídeo.
    ComoCpu,
}

impl Descodificacion {
    /// La GPU si el vídeo es AV1 (lo que graba libobs) y esta máquina puede;
    /// si no, la CPU. En H.264 la CPU va igual de rápida y no depende de lo
    /// vieja que sea la gráfica.
    ///
    /// No basta con mirar el códec: con los fotogramas en la gráfica, ffmpeg
    /// ya no cae solo a la CPU si no sabe descodificarlo, sino que falla. Por
    /// eso se prueba con un fotograma, y tiene que ser el primero del vídeo:
    /// en un AV1 cortado sin recodificar (un clip, un VOD importado) la gráfica
    /// se come ese fotograma, y quien cuenta fotogramas leería todo corrido uno.
    /// `VOD_MINIMAP_HWACCEL=off` la quita.
    pub(crate) fn de(ffmpeg: &str, video: &str) -> Descodificacion {
        if std::env::var("VOD_MINIMAP_HWACCEL").is_ok_and(|v| v.trim().eq_ignore_ascii_case("off")) {
            return Descodificacion::Cpu;
        }
        let gpu = Descodificacion::Gpu;
        let filtro = gpu.filtro(None, Bajada::ComoCpu, None).unwrap_or_default();
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "info"]).args(gpu.entrada());
        cmd.args(["-i", video, "-map", "0:v:0", "-frames:v", "1", "-vf", &filtro]);
        cmd.args(["-fps_mode", "passthrough", "-f", "framecrc", "-"]);
        match crate::proc::hide_console(&mut cmd).stdin(Stdio::null()).output() {
            Ok(o)
                if o.status.success()
                    && String::from_utf8_lossy(&o.stderr).contains("Video: av1")
                    && empieza_en_cero(&String::from_utf8_lossy(&o.stdout)) =>
            {
                gpu
            }
            _ => Descodificacion::Cpu,
        }
    }

    /// Lo que va antes de `-i`.
    pub(crate) fn entrada(self) -> &'static [&'static str] {
        match self {
            Descodificacion::Cpu => &[],
            Descodificacion::Gpu => &["-hwaccel", "d3d11va", "-hwaccel_output_format", "d3d11"],
        }
    }

    /// La cadena de `-vf`: primero se eligen los fotogramas (`fps`, `select`),
    /// luego se bajan de la gráfica si están allí y al final `resto` (recortes).
    pub(crate) fn filtro(self, elegir: Option<&str>, bajada: Bajada, resto: Option<&str>) -> Option<String> {
        let bajar = match (self, bajada) {
            (Descodificacion::Cpu, _) => None,
            (Descodificacion::Gpu, Bajada::Nv12) => Some("hwdownload,format=nv12"),
            (Descodificacion::Gpu, Bajada::ComoCpu) => Some("hwdownload,format=nv12,format=yuv420p"),
        };
        let v: Vec<&str> = [elegir, bajar, resto].into_iter().flatten().collect();
        (!v.is_empty()).then(|| v.join(","))
    }
}

/// Si el primer fotograma de una salida `framecrc` («pista, dts, pts, …») es
/// el del instante 0.
fn empieza_en_cero(framecrc: &str) -> bool {
    framecrc
        .lines()
        .find(|l| !l.starts_with('#'))
        .and_then(|l| l.split(',').nth(2))
        .is_some_and(|pts| pts.trim() == "0")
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
/// Su salida la lee otro hilo, algún fotograma por delante: mientras quien
/// llama procesa uno, ffmpeg ya está descodificando el siguiente en vez de
/// esperar con la tubería llena.
pub struct Lector {
    /// Compartido por los dos lectores de [`Lector::lanzar_dos`].
    hijo: Arc<Mutex<Child>>,
    /// El segundo de una pareja: soltarlo no para a ffmpeg, que sigue
    /// trabajando para el primero.
    segundo: bool,
    acabado: bool,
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
fn leer_entero(salida: &mut impl Read, buf: &mut [u8]) -> io::Result<bool> {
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

/// El bucle del hilo lector. Con `apurar`, si ya nadie recoge fotogramas se
/// sigue leyendo sin guardar nada: cerrar la tubería sería un fallo de ffmpeg
/// que también cortaría la otra salida.
fn repartir(
    mut salida: impl Read,
    tam: usize,
    dar: SyncSender<io::Result<Vec<u8>>>,
    recoger: Receiver<Vec<u8>>,
    apurar: bool,
) {
    loop {
        let mut buf = recoger.try_recv().unwrap_or_default();
        buf.resize(tam, 0);
        let r = match leer_entero(&mut salida, &mut buf) {
            Ok(true) => Ok(buf),
            Ok(false) => break,
            Err(e) => Err(e),
        };
        let fin = r.is_err();
        // Sin nadie al otro lado (`terminar`), se deja de leer: al soltar la
        // tubería, ffmpeg termina.
        if dar.send(r).is_err() {
            if apurar && !fin {
                let _ = io::copy(&mut salida, &mut io::sink());
            }
            break;
        }
        if fin {
            break;
        }
    }
}

/// Lee el stderr de ffmpeg línea a línea (cortada en `\n`, sin él).
fn leer_errores(err: impl Read + Send + 'static, mut linea_err: impl FnMut(&[u8]) + Send + 'static) -> JoinHandle<()> {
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
}

fn tam_de(ancho: usize, alto: usize) -> io::Result<usize> {
    match ancho.checked_mul(alto).and_then(|n| n.checked_mul(3)) {
        Some(n) if n > 0 => Ok(n),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "fotograma vacío")),
    }
}

/// Una de las dos lecturas de [`Lector::lanzar_dos`].
pub struct Salida<'a> {
    /// La cadena de `-vf`. Tiene que dejar los fotogramas en `ancho × alto`.
    pub filtro: &'a str,
    pub ancho: usize,
    pub alto: usize,
    /// Fotogramas que se leen por adelantado. Los dos lectores salen del mismo
    /// ffmpeg, así que el que se atasca frena al otro.
    pub cola: usize,
}

/// Los argumentos de ffmpeg para dos lecturas BGR de un vídeo: la primera por
/// la salida estándar y la segunda a `tuberia`.
fn argumentos_dos(video: &str, entrada: &[&str], a: &Salida, b: &Salida, tuberia: &str) -> Vec<String> {
    let grafo = format!("[0:v:0]split[a][b];[a]{}[x];[b]{}[y]", a.filtro, b.filtro);
    let mut v: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"].map(String::from).to_vec();
    v.extend(entrada.iter().map(|s| s.to_string()));
    v.extend(["-i", video, "-filter_complex", &grafo].map(String::from));
    for (mapa, destino) in [("[x]", "-"), ("[y]", tuberia)] {
        v.extend(["-map", mapa, "-f", "rawvideo", "-pix_fmt", "bgr24", destino].map(String::from));
    }
    v
}

impl Lector {
    /// Lanza ffmpeg. Cada línea de su stderr (cortada en `\n`, sin él) va a
    /// `linea_err` desde otro hilo, que la lee mientras tanto para que ffmpeg
    /// no se quede bloqueado con la tubería llena.
    pub fn lanzar(ffmpeg: &str, p: &Peticion, linea_err: impl FnMut(&[u8]) + Send + 'static) -> io::Result<Lector> {
        Lector::lanzar_con_cola(ffmpeg, p, COLA, linea_err)
    }

    /// Como [`Lector::lanzar`], leyendo hasta `cola` fotogramas por adelantado.
    /// Para quien procesa por lotes: ffmpeg llena el siguiente mientras tanto.
    pub fn lanzar_con_cola(
        ffmpeg: &str,
        p: &Peticion,
        cola: usize,
        linea_err: impl FnMut(&[u8]) + Send + 'static,
    ) -> io::Result<Lector> {
        let tam = tam_de(p.ancho, p.alto)?;
        let mut cmd = Command::new(ffmpeg);
        cmd.args(argumentos(p)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::proc::hide_console(&mut cmd);
        let mut hijo = cmd.spawn()?;
        let (dar, fotogramas) = sync_channel(cola.max(1));
        let (usados, recoger) = channel();
        let lectura = hijo
            .stdout
            .take()
            .map(|salida| std::thread::spawn(move || repartir(salida, tam, dar, recoger, false)));
        let errores = hijo.stderr.take().map(|err| leer_errores(err, linea_err));
        Ok(Lector {
            hijo: Arc::new(Mutex::new(hijo)),
            segundo: false,
            acabado: false,
            fotogramas: Some(fotogramas),
            usados: Some(usados),
            lectura,
            errores,
            tam,
        })
    }

    /// Dos lecturas BGR del mismo vídeo con **una** sola descodificación, que
    /// es lo que cuesta: el minimapa y el HUD de una partida en un AV1 1440p60
    /// tardan juntos lo que uno solo.
    ///
    /// Cada lector va en su hilo y a su ritmo, pero salen del mismo ffmpeg:
    /// hay que consumir (o soltar) los dos. Manda el primero: si se suelta sin
    /// [`terminar`](Lector::terminar), ffmpeg muere y el segundo se queda a
    /// medias, con un estado de salida que no es de éxito. Soltar el segundo no
    /// afecta al primero.
    ///
    /// La segunda salida va por una tubería con nombre de Windows; en otros
    /// sistemas devuelve error y quien llama hace dos lecturas.
    #[cfg(windows)]
    pub fn lanzar_dos(
        ffmpeg: &str,
        video: &str,
        entrada: &[&str],
        a: &Salida,
        b: &Salida,
        linea_err: impl FnMut(&[u8]) + Send + 'static,
    ) -> io::Result<(Lector, Lector)> {
        let (tam_a, tam_b) = (tam_de(a.ancho, a.alto)?, tam_de(b.ancho, b.alto)?);
        let tuberia = format!(r"\\.\pipe\wardline-{}", uuid::Uuid::new_v4());
        // Un runtime de un solo hilo sólo para esperar la conexión y leer: así
        // la espera se puede cortar si ffmpeg muere antes de abrir la tubería.
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let servidor = {
            let _dentro = rt.enter();
            tokio::net::windows::named_pipe::ServerOptions::new()
                .access_outbound(false)
                .first_pipe_instance(true)
                .in_buffer_size(tam_b.min(4 << 20) as u32)
                .create(&tuberia)?
        };
        let mut cmd = Command::new(ffmpeg);
        cmd.args(argumentos_dos(video, entrada, a, b, &tuberia));
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::proc::hide_console(&mut cmd);
        let mut hijo = cmd.spawn()?;
        let (dar_a, fotogramas_a) = sync_channel(a.cola.max(1));
        let (dar_b, fotogramas_b) = sync_channel(b.cola.max(1));
        let (usados_a, recoger_a) = channel();
        let (usados_b, recoger_b) = channel();
        let lectura_a = hijo
            .stdout
            .take()
            .map(|salida| std::thread::spawn(move || repartir(salida, tam_a, dar_a, recoger_a, false)));
        let errores = hijo.stderr.take().map(|err| leer_errores(err, linea_err));
        let hijo = Arc::new(Mutex::new(hijo));
        let vigilado = hijo.clone();
        let lectura_b = std::thread::spawn(move || {
            let conectado = rt.block_on(async {
                loop {
                    let espera = std::time::Duration::from_millis(200);
                    match tokio::time::timeout(espera, servidor.connect()).await {
                        Ok(r) => return r.is_ok(),
                        // ffmpeg murió sin abrirla: nadie va a conectarse.
                        Err(_) if vigilado.lock().map_or(true, |mut h| !matches!(h.try_wait(), Ok(None))) => {
                            return false
                        }
                        Err(_) => {}
                    }
                }
            });
            if conectado {
                repartir(Tuberia { rt, servidor }, tam_b, dar_b, recoger_b, true);
            }
        });
        let primero = Lector {
            hijo: hijo.clone(),
            segundo: false,
            acabado: false,
            fotogramas: Some(fotogramas_a),
            usados: Some(usados_a),
            lectura: lectura_a,
            errores,
            tam: tam_a,
        };
        let segundo = Lector {
            hijo,
            segundo: true,
            acabado: false,
            fotogramas: Some(fotogramas_b),
            usados: Some(usados_b),
            lectura: Some(lectura_b),
            errores: None,
            tam: tam_b,
        };
        Ok((primero, segundo))
    }

    #[cfg(not(windows))]
    pub fn lanzar_dos(
        _ffmpeg: &str,
        _video: &str,
        _entrada: &[&str],
        _a: &Salida,
        _b: &Salida,
        _linea_err: impl FnMut(&[u8]) + Send + 'static,
    ) -> io::Result<(Lector, Lector)> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "dos lecturas a la vez: sólo en Windows"))
    }

    /// Bytes de un fotograma.
    #[allow(dead_code)]
    pub fn tam(&self) -> usize {
        self.tam
    }

    /// El PID de ffmpeg, para poder pararlo desde otro hilo (`taskkill`): al
    /// morir, [`Lector::siguiente`] deja de dar fotogramas.
    pub fn id(&self) -> Option<u32> {
        self.hijo.lock().ok().map(|h| h.id())
    }

    /// El siguiente fotograma entero en `buf`. `false` cuando se acaba: lo
    /// que quede a medias al final no es un fotograma.
    pub fn siguiente(&mut self, buf: &mut Vec<u8>) -> io::Result<bool> {
        let Some(fotogramas) = self.fotogramas.as_ref() else { return Ok(false) };
        match fotogramas.recv() {
            Ok(Ok(mut nuevo)) => {
                std::mem::swap(buf, &mut nuevo);
                self.devolver(nuevo);
                Ok(true)
            }
            Ok(Err(e)) => Err(e),
            // El hilo lector acabó: lo que quedara a medias no es un fotograma.
            Err(_) => Ok(false),
        }
    }

    /// Un búfer ya usado, para que el hilo lector lo aproveche.
    pub fn devolver(&self, buf: Vec<u8>) {
        if buf.len() == self.tam {
            if let Some(u) = &self.usados {
                let _ = u.send(buf);
            }
        }
    }

    /// Espera a que ffmpeg acabe y a que se haya leído todo su stderr.
    pub fn terminar(mut self) -> io::Result<ExitStatus> {
        // Sin nadie que recoja fotogramas, el hilo lector suelta la tubería
        // y un ffmpeg al que ya no se le leen termina en vez de quedarse
        // esperando.
        self.fotogramas = None;
        self.usados = None;
        // Sin quedarse con el cerrojo mientras espera: el otro lector de la
        // pareja tiene que poder matar a ffmpeg.
        let estado = loop {
            match self.hijo.lock().map_err(|_| io::Error::other("ffmpeg: estado interno corrupto"))?.try_wait() {
                Ok(Some(e)) => break Ok(e),
                Ok(None) => {}
                Err(e) => break Err(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        self.acabado = true;
        for h in [self.lectura.take(), self.errores.take()].into_iter().flatten() {
            let _ = h.join();
        }
        estado
    }
}

/// La tubería con nombre ya conectada, leída de forma bloqueante.
#[cfg(windows)]
struct Tuberia {
    rt: tokio::runtime::Runtime,
    servidor: tokio::net::windows::named_pipe::NamedPipeServer,
}

#[cfg(windows)]
impl Read for Tuberia {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use tokio::io::AsyncReadExt;
        match self.rt.block_on(self.servidor.read(buf)) {
            // ffmpeg cerró su lado: es el final, no un fallo.
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(0),
            r => r,
        }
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
        if self.acabado || self.segundo {
            return;
        }
        if let Ok(mut hijo) = self.hijo.lock() {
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
    fn el_primer_fotograma_tiene_que_ser_el_del_cero() {
        let cabecera = "#software: Lavf\n#tb 0: 1/60\n";
        assert!(empieza_en_cero(&format!("{cabecera}0,          0,          0,        1,      384, 0x2e8e6199\n")));
        assert!(!empieza_en_cero(&format!("{cabecera}0,          1,          1,        1,      384, 0x75a376fa\n")));
        assert!(!empieza_en_cero(cabecera));
    }

    #[test]
    fn primero_se_elige_y_luego_se_baja() {
        let (cpu, gpu) = (Descodificacion::Cpu, Descodificacion::Gpu);
        let f = |d: Descodificacion, b| d.filtro(Some("fps=2.0"), b, Some("crop=4:2:0:0"));
        assert_eq!(f(cpu, Bajada::Nv12).unwrap(), "fps=2.0,crop=4:2:0:0");
        assert_eq!(f(cpu, Bajada::ComoCpu), f(cpu, Bajada::Nv12));
        assert_eq!(f(gpu, Bajada::Nv12).unwrap(), "fps=2.0,hwdownload,format=nv12,crop=4:2:0:0");
        assert_eq!(gpu.filtro(None, Bajada::ComoCpu, None).unwrap(), "hwdownload,format=nv12,format=yuv420p");
        // Sin nada que hacer no hay `-vf`.
        assert_eq!(cpu.filtro(None, Bajada::ComoCpu, None), None);
        assert!(cpu.entrada().is_empty());
    }

    #[test]
    fn argumentos_de_dos_lecturas() {
        let a = Salida { filtro: "fps=2.0", ancho: 4, alto: 2, cola: 1 };
        let b = Salida { filtro: "fps=8.0", ancho: 2, alto: 2, cola: 1 };
        assert_eq!(
            argumentos_dos("v.mp4", &["-hwaccel", "d3d11va"], &a, &b, r"\\.\pipe\p"),
            [
                "-hide_banner", "-loglevel", "error", "-y", "-hwaccel", "d3d11va", "-i", "v.mp4", "-filter_complex",
                "[0:v:0]split[a][b];[a]fps=2.0[x];[b]fps=8.0[y]", "-map", "[x]", "-f", "rawvideo", "-pix_fmt",
                "bgr24", "-", "-map", "[y]", "-f", "rawvideo", "-pix_fmt", "bgr24", r"\\.\pipe\p"
            ]
        );
    }

    /// Un vídeo sintético de `segundos` a 30 fps, con el ffmpeg de `LR_FFMPEG`.
    fn sintetico(ffmpeg: &str, nombre: &str, segundos: u32) -> std::path::PathBuf {
        let v = std::env::temp_dir().join(format!("lr_frames_{nombre}_{}.mp4", std::process::id()));
        let fuente = format!("testsrc2=size=320x240:rate=30:duration={segundos}");
        let st = Command::new(ffmpeg)
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &fuente, "-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&v)
            .status()
            .unwrap();
        assert!(st.success());
        v
    }

    fn todos(mut l: Lector) -> (Vec<Vec<u8>>, ExitStatus) {
        let (mut v, mut buf) = (Vec::new(), Vec::new());
        while l.siguiente(&mut buf).unwrap() {
            v.push(buf.clone());
        }
        (v, l.terminar().unwrap())
    }

    /// Las dos lecturas de un ffmpeg son las de dos ffmpeg, soltar la segunda
    /// no corta la primera y soltar la primera acaba con la segunda. Pide
    /// `LR_FFMPEG`.
    #[cfg(windows)]
    #[test]
    fn dos_lecturas_como_por_separado() {
        let Ok(ffmpeg) = std::env::var("LR_FFMPEG") else { return };
        let v = sintetico(&ffmpeg, "dos", 20);
        let video = v.to_str().unwrap();
        let (fa, fb) = ("fps=2.0,crop=64:48:10:10", "fps=8.0,crop=100:20:0:200");
        let sola = |filtro: &str, ancho, alto| {
            let p = Peticion {
                video, loglevel: "error", entrada: &[], filtro: Some(filtro), salida: &[], pixel: Pixel::Bgr24, ancho, alto,
            };
            todos(Lector::lanzar(&ffmpeg, &p, |_| {}).unwrap()).0
        };
        let (a, b) = (sola(fa, 64, 48), sola(fb, 100, 20));
        assert_eq!((a.len(), b.len()), (40, 160));
        let dos = || {
            let sa = Salida { filtro: fa, ancho: 64, alto: 48, cola: 4 };
            let sb = Salida { filtro: fb, ancho: 100, alto: 20, cola: 1 };
            Lector::lanzar_dos(&ffmpeg, video, &[], &sa, &sb, |_| {}).unwrap()
        };

        let (la, lb) = dos();
        let hilo = std::thread::spawn(move || todos(lb));
        let (ra, ea) = todos(la);
        let (rb, eb) = hilo.join().unwrap();
        assert!(ea.success() && eb.success());
        assert!(ra == a && rb == b);

        let (la, lb) = dos();
        drop(lb);
        let (ra, ea) = todos(la);
        assert!(ea.success() && ra == a);

        let (la, lb) = dos();
        drop(la);
        assert!(!todos(lb).1.success());

        // ffmpeg muere sin abrir la tubería: nadie se queda esperando.
        let sa = Salida { filtro: fa, ancho: 64, alto: 48, cola: 1 };
        let sb = Salida { filtro: fb, ancho: 100, alto: 20, cola: 1 };
        let (la, lb) = Lector::lanzar_dos(&ffmpeg, "no-existe.mp4", &[], &sa, &sb, |_| {}).unwrap();
        assert!(!todos(la).1.success() && !todos(lb).1.success());
        std::fs::remove_file(&v).unwrap();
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
