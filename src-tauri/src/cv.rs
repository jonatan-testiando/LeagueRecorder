//! Las piezas de OpenCV que usaban los scripts de Python, hechas a mano con
//! su misma aritmética: lo que sale de aquí es bit a bit lo que daba `cv2`
//! (comprobado contra OpenCV 4.13, el del runtime empaquetado).
//!
//! - [`bgr_a_hsv`]: `cv2.cvtColor(.., COLOR_BGR2HSV)` de 8 bits.
//! - [`en_rango`]: `cv2.inRange`; [`clasificar`] hace varios a la vez sobre
//!   una imagen BGR sin guardar su HSV.
//! - [`componentes`]: `cv2.connectedComponentsWithStats(.., 8)`.
//! - [`cierre_horizontal`]: `cv2.morphologyEx(.., MORPH_CLOSE, k)` con
//!   `k = getStructuringElement(MORPH_RECT, (ancho, 1))`.
//!
//! Las usan [`crate::oleadas`] y [`crate::barras`].

pub(crate) type Hsv = [u8; 3];

const HSV_SHIFT: i32 = 12;

/// Las tablas de `RGB2HSV_b` de OpenCV: `saturate_cast<int>` redondea al par.
fn tablas_hsv() -> &'static ([i32; 256], [i32; 256]) {
    static T: std::sync::OnceLock<([i32; 256], [i32; 256])> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let (mut s, mut h) = ([0i32; 256], [0i32; 256]);
        for i in 1..256 {
            s[i] = ((255 << HSV_SHIFT) as f64 / i as f64).round_ties_even() as i32;
            h[i] = ((180 << HSV_SHIFT) as f64 / (6.0 * i as f64)).round_ties_even() as i32;
        }
        (s, h)
    })
}

/// `cv2.cvtColor(.., COLOR_BGR2HSV)` de un píxel de 8 bits: H en 0..180, con
/// la aritmética entera de OpenCV (no la fórmula en coma flotante).
pub(crate) fn bgr_a_hsv(b: u8, g: u8, r: u8) -> Hsv {
    let (t_s, t_h) = tablas_hsv();
    hsv_con(t_s, t_h, b, g, r)
}

/// [`bgr_a_hsv`] con las tablas ya en la mano, para los bucles por píxel.
#[inline(always)]
fn hsv_con(t_s: &[i32; 256], t_h: &[i32; 256], b: u8, g: u8, r: u8) -> Hsv {
    let (b, g, r) = (b as i32, g as i32, r as i32);
    let v = b.max(g).max(r);
    let diff = v - b.min(g).min(r);
    let vr = if v == r { -1 } else { 0 };
    let vg = if v == g { -1 } else { 0 };
    let s = (diff * t_s[v as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
    let h = (vr & (g - b)) + (!vr & ((vg & (b - r + 2 * diff)) + (!vg & (r - g + 4 * diff))));
    let mut h = (h * t_h[diff as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
    if h < 0 {
        h += 180;
    }
    [h as u8, s as u8, v as u8]
}

/// El HSV del píxel `i` de una imagen BGR.
#[inline]
pub(crate) fn hsv_en(fr: &[u8], i: usize) -> Hsv {
    bgr_a_hsv(fr[3 * i], fr[3 * i + 1], fr[3 * i + 2])
}

/// `cv2.inRange` de varios rangos a la vez sobre una imagen BGR, sin guardar
/// el HSV: el bit `i` de cada byte es `en_rango(hsv, rangos[i])`. Hasta 8.
pub(crate) fn clasificar<const N: usize>(fr: &[u8], rangos: &[(Hsv, Hsv); N]) -> Vec<u8> {
    const { assert!(N <= 8, "como mucho 8 rangos") };
    let (t_s, t_h) = tablas_hsv();
    // V es el máximo de los tres: por debajo del menor V pedido no entra en
    // ningún rango, y no hace falta el resto de la conversión.
    let v_min = rangos.iter().map(|r| r.0[2]).min().unwrap_or(0);
    // `inRange` es un intervalo por canal: para cada valor de cada canal, los
    // rangos que lo admiten. Un píxel cumple los que admiten sus tres canales.
    let mut admite = [[0u8; 256]; 3];
    for (i, (lo, hi)) in rangos.iter().enumerate() {
        for (c, tabla) in admite.iter_mut().enumerate() {
            for t in tabla.iter_mut().take(hi[c] as usize + 1).skip(lo[c] as usize) {
                *t |= 1 << i;
            }
        }
    }
    let trozo = move |fr: &[u8], out: &mut [u8]| {
        for (o, p) in out.iter_mut().zip(fr.chunks_exact(3)) {
            let (b, g, r) = (p[0], p[1], p[2]);
            *o = if b.max(g).max(r) < v_min {
                0
            } else {
                let [h, s, v] = hsv_con(t_s, t_h, b, g, r);
                admite[0][h as usize] & admite[1][s as usize] & admite[2][v as usize]
            };
        }
    };
    let n = fr.len() / 3;
    let mut out = vec![0u8; n];
    // Un fotograma entero (3,7 M píxeles en 1440p) se reparte en franjas, una
    // por hilo, como hace OpenCV con `cvtColor`. Uno pequeño no compensa.
    let hilos = std::thread::available_parallelism().map_or(1, |h| h.get()).min(8);
    if hilos < 2 || n < 1 << 18 {
        trozo(fr, &mut out);
        return out;
    }
    let por = n.div_ceil(hilos);
    std::thread::scope(|s| {
        for (o, f) in out.chunks_mut(por).zip(fr.chunks(por * 3)) {
            s.spawn(move || trozo(f, o));
        }
    });
    out
}

/// `cv2.inRange`: los dos extremos entran.
/// Es la definición que cumple [`clasificar`]; fuera de las pruebas sólo se
/// usa a través de él.
#[inline(always)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn en_rango(p: Hsv, (lo, hi): (Hsv, Hsv)) -> bool {
    (lo[0] <= p[0]) & (p[0] <= hi[0]) & (lo[1] <= p[1]) & (p[1] <= hi[1]) & (lo[2] <= p[2]) & (p[2] <= hi[2])
}

/// Las estadísticas de `connectedComponentsWithStats` de una mancha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Componente {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) ancho: i32,
    pub(crate) alto: i32,
    pub(crate) area: i32,
}

/// Manchas de una máscara con 8-conectividad, sin el fondo, en el orden de las
/// etiquetas de OpenCV. Su algoritmo (Spaghetti, y antes BBDT) recorre la
/// imagen en bloques de 2×2 y numera cada mancha por el primer bloque en que
/// aparece; aquí se ordena por lo mismo. El orden importa: es el de los
/// puntos en `oleadas.json`.
///
/// Se hace por tramos de cada fila (unión de los que se tocan con la fila de
/// encima, en 8-conectividad), sin recorrer píxel a píxel cada mancha. Dos
/// manchas no pueden empezar en el mismo bloque de 2×2: sus píxeles se tocan.
pub(crate) fn componentes(m: &[bool], w: usize, h: usize) -> Vec<Componente> {
    #[derive(Clone, Copy)]
    struct Acum {
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        area: usize,
        bloque: usize,
    }
    const VACIO: Acum = Acum { x0: usize::MAX, y0: usize::MAX, x1: 0, y1: 0, area: 0, bloque: usize::MAX };
    fn junta(a: &mut Acum, b: &Acum) {
        a.x0 = a.x0.min(b.x0);
        a.y0 = a.y0.min(b.y0);
        a.x1 = a.x1.max(b.x1);
        a.y1 = a.y1.max(b.y1);
        a.area += b.area;
        a.bloque = a.bloque.min(b.bloque);
    }
    fn raiz(padre: &mut [usize], mut i: usize) -> usize {
        while padre[i] != i {
            padre[i] = padre[padre[i]];
            i = padre[i];
        }
        i
    }
    let bloques_fila = w.div_ceil(2);
    let mut padre: Vec<usize> = Vec::new();
    let mut acum: Vec<Acum> = Vec::new();
    // Tramos `[inicio, fin)` con su etiqueta, de la fila anterior y de esta.
    let mut antes: Vec<(usize, usize, usize)> = Vec::new();
    let mut ahora: Vec<(usize, usize, usize)> = Vec::new();
    for (y, fila) in m.chunks_exact(w.max(1)).take(h).enumerate() {
        ahora.clear();
        let (mut x, mut j) = (0, 0);
        while let Some(p) = fila[x..].iter().position(|&b| b) {
            let s = x + p;
            let e = fila[s..].iter().position(|&b| !b).map_or(w, |q| s + q);
            x = e;
            // Los de encima que tocan `[s-1, e]`: empiezan antes de `e + 1` y
            // acaban después de `s - 1`.
            while j < antes.len() && antes[j].1 < s {
                j += 1;
            }
            let mut et = usize::MAX;
            let mut k = j;
            while k < antes.len() && antes[k].0 <= e {
                let r = raiz(&mut padre, antes[k].2);
                if et == usize::MAX {
                    et = r;
                } else if r != et {
                    let (a, b) = (et.min(r), et.max(r));
                    padre[b] = a;
                    et = a;
                }
                k += 1;
            }
            if et == usize::MAX {
                et = padre.len();
                padre.push(et);
                acum.push(VACIO);
            }
            let tramo = Acum { x0: s, y0: y, x1: e - 1, y1: y, area: e - s, bloque: (y / 2) * bloques_fila + s / 2 };
            junta(&mut acum[et], &tramo);
            ahora.push((s, e, et));
            if x >= w {
                break;
            }
        }
        std::mem::swap(&mut antes, &mut ahora);
    }
    for i in 0..padre.len() {
        let r = raiz(&mut padre, i);
        if r != i {
            let a = acum[i];
            junta(&mut acum[r], &a);
        }
    }
    let mut out: Vec<(usize, Componente)> = (0..padre.len())
        .filter(|&i| padre[i] == i)
        .map(|i| {
            let a = acum[i];
            let c = Componente {
                x: a.x0 as i32,
                y: a.y0 as i32,
                ancho: (a.x1 - a.x0 + 1) as i32,
                alto: (a.y1 - a.y0 + 1) as i32,
                area: a.area as i32,
            };
            (a.bloque, c)
        })
        .collect();
    out.sort_by_key(|(b, _)| *b);
    out.into_iter().map(|(_, c)| c).collect()
}

/// [`cierre_horizontal`] de la máscara que da `pixel` para cada índice.
///
/// `dilate` y `erode` con un rectángulo `ancho × 1` y el ancla por defecto
/// (`ancho / 2`): cada píxel mira de `x - ancho/2` a `x - ancho/2 + ancho - 1`. Fuera de la imagen no
/// cuenta: es el borde por defecto de OpenCV (`BORDER_CONSTANT` con el valor
/// que no cambia el resultado, el mínimo al dilatar y el máximo al erosionar).
///
/// El elemento es horizontal, así que cada fila va por su cuenta, y se hace
/// por tramos: un tramo `[s, e)` de la máscara dilata a
/// `[s - (ancho - 1 - ancla), e + ancla)`, recortado a la fila; los que se
/// solapan o se tocan forman un tramo `[S, E)` de la dilatada. Al erosionar,
/// `x` queda si su ventana (recortada) cabe en uno de ellos: `x - ancla >= S`
/// (o `S = 0`) y `x + ancho - 1 - ancla < E` (o `E = w`).
fn cierre_de(pixel: impl Fn(usize) -> bool, w: usize, h: usize, ancho: usize) -> Vec<bool> {
    let ancho = ancho.max(1);
    let ancla = ancho / 2;
    let (izq, der) = (ancho - 1 - ancla, ancla);
    let mut out = vec![false; w * h];
    for (y, o) in out.chunks_exact_mut(w.max(1)).take(h).enumerate() {
        let base = y * w;
        // El tramo de la dilatada que se está alargando.
        let mut abierto: Option<(usize, usize)> = None;
        let cierra = |o: &mut [bool], (s, e): (usize, usize)| {
            let a = if s == 0 { 0 } else { s + ancla };
            let b = if e == w { w } else { (e + 1).saturating_sub(ancho - ancla) };
            if a < b {
                o[a..b].fill(true);
            }
        };
        let mut x = 0;
        while x < w {
            if !pixel(base + x) {
                x += 1;
                continue;
            }
            let s = x;
            while x < w && pixel(base + x) {
                x += 1;
            }
            let (ds, de) = (s.saturating_sub(izq), (x + der).min(w));
            abierto = match abierto {
                Some((a, b)) if ds <= b => Some((a, b.max(de))),
                Some(t) => {
                    cierra(o, t);
                    Some((ds, de))
                }
                None => Some((ds, de)),
            };
        }
        if let Some(t) = abierto {
            cierra(o, t);
        }
    }
    out
}

/// `cv2.morphologyEx(m, MORPH_CLOSE, getStructuringElement(MORPH_RECT,
/// (ancho, 1)))` sobre una máscara binaria: `dilate` y luego `erode`, una
/// iteración cada uno, con el mismo elemento y ancla.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn cierre_horizontal(m: &[bool], w: usize, h: usize, ancho: usize) -> Vec<bool> {
    cierre_de(|i| m[i], w, h, ancho)
}

/// [`cierre_horizontal`] de la máscara de los píxeles con `bit` en `clases`
/// (la salida de [`clasificar`]).
pub(crate) fn cierre_horizontal_bit(clases: &[u8], bit: u8, w: usize, h: usize, ancho: usize) -> Vec<bool> {
    cierre_de(|i| clases[i] & bit != 0, w, h, ancho)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mascara(filas: &[&str]) -> (Vec<bool>, usize, usize) {
        let w = filas[0].len();
        (filas.iter().flat_map(|f| f.bytes().map(|c| c == b'#')).collect(), w, filas.len())
    }

    fn texto(m: &[bool], w: usize) -> Vec<String> {
        m.chunks(w).map(|f| f.iter().map(|&b| if b { '#' } else { '.' }).collect()).collect()
    }

    #[test]
    fn el_cierre_tapa_huecos_estrechos() {
        // Ancho 3 (ancla 1): un hueco de 1 se cierra, uno de 3 no. Resultados
        // apuntados de `cv2.morphologyEx` (OpenCV 4.13).
        let (m, w, h) = mascara(&["##.##...#", "#.#......"]);
        assert_eq!(texto(&cierre_horizontal(&m, w, h, 3), w), ["#####...#", "###......"]);
    }

    #[test]
    fn el_cierre_con_ancho_par_no_es_simetrico() {
        // Ancho 4 (ancla 2): cada píxel mira de x-2 a x+1, al dilatar y al
        // erosionar (OpenCV no refleja el elemento), así que lo cerrado se
        // corre: un punto suelto se mueve uno a la derecha, y uno pegado al
        // borde derecho desaparece. Resultados apuntados de `cv2.morphologyEx`.
        let (m, w, h) = mascara(&["#..#....", "..#.....", "#.......", ".......#"]);
        assert_eq!(texto(&cierre_horizontal(&m, w, h, 4), w), ["#####...", "...#....", "##......", "........"]);
        let (m, w, h) = mascara(&["#...#..."]);
        assert_eq!(texto(&cierre_horizontal(&m, w, h, 4), w), ["######.."]);
        let (m, w, h) = mascara(&["#....#.."]);
        assert_eq!(texto(&cierre_horizontal(&m, w, h, 4), w), ["##....##"]);
    }

    /// Máscaras pseudoaleatorias, con más o menos relleno.
    fn aleatorias() -> Vec<(Vec<bool>, usize, usize)> {
        let mut s: u64 = 0x2545_f491_4f6c_dd1d;
        let mut azar = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let mut v = Vec::new();
        for n in 0..300 {
            let (w, h) = (1 + (azar() % 40) as usize, 1 + (azar() % 30) as usize);
            let p = [5, 20, 50, 80, 95][n % 5];
            v.push(((0..w * h).map(|_| azar() % 100 < p).collect(), w, h));
        }
        v
    }

    /// Las dos pasadas tal cual las define OpenCV, píxel a píxel.
    fn cierre_de_referencia(m: &[bool], w: usize, h: usize, ancho: usize) -> Vec<bool> {
        let ancla = ancho / 2;
        let pasada = |m: &[bool], todos: bool| -> Vec<bool> {
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    let mut ventana = (x as i64 - ancla as i64..x as i64 - ancla as i64 + ancho as i64)
                        .filter(|&xx| xx >= 0 && xx < w as i64)
                        .map(|xx| m[y * w + xx as usize]);
                    if todos { ventana.all(|b| b) } else { ventana.any(|b| b) }
                })
                .collect()
        };
        pasada(&pasada(m, false), true)
    }

    #[test]
    fn el_cierre_por_tramos_es_el_de_la_definicion() {
        for (n, (m, w, h)) in aleatorias().into_iter().enumerate() {
            for ancho in 1..=9 {
                assert_eq!(cierre_horizontal(&m, w, h, ancho), cierre_de_referencia(&m, w, h, ancho), "caso {n}, ancho {ancho}");
            }
        }
    }

    /// Relleno píxel a píxel con 8-conectividad, ordenado por el primer bloque de 2×2.
    fn componentes_de_referencia(m: &[bool], w: usize, h: usize) -> Vec<Componente> {
        let mut visto = vec![false; w * h];
        let mut out: Vec<(usize, Componente)> = Vec::new();
        for inicio in 0..w * h {
            if !m[inicio] || visto[inicio] {
                continue;
            }
            visto[inicio] = true;
            let mut pila = vec![inicio];
            let (mut x0, mut y0, mut x1, mut y1, mut area, mut bloque) = (w, h, 0, 0, 0, usize::MAX);
            while let Some(i) = pila.pop() {
                let (x, y) = (i % w, i / w);
                area += 1;
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                bloque = bloque.min((y / 2) * w.div_ceil(2) + x / 2);
                for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                        let j = ny * w + nx;
                        if m[j] && !visto[j] {
                            visto[j] = true;
                            pila.push(j);
                        }
                    }
                }
            }
            let c = Componente { x: x0 as i32, y: y0 as i32, ancho: (x1 - x0 + 1) as i32, alto: (y1 - y0 + 1) as i32, area };
            out.push((bloque, c));
        }
        out.sort_by_key(|(b, _)| *b);
        out.into_iter().map(|(_, c)| c).collect()
    }

    #[test]
    fn componentes_por_tramos_son_los_del_relleno() {
        for (n, (m, w, h)) in aleatorias().into_iter().enumerate() {
            assert_eq!(componentes(&m, w, h), componentes_de_referencia(&m, w, h), "caso {n} ({w}x{h})");
        }
    }

    #[test]
    fn clasificar_es_en_rango_del_hsv() {
        let rangos = [([18, 150, 150], [30, 255, 255]), ([96, 150, 140], [106, 255, 255]), ([0, 140, 90], [7, 255, 255])];
        // Todos los colores con un paso de 3 en cada canal, más los extremos.
        let fr: Vec<u8> = (0..=255u8)
            .step_by(3)
            .flat_map(|b| (0..=255u8).step_by(3).flat_map(move |g| (0..=255u8).step_by(3).flat_map(move |r| [b, g, r])))
            .collect();
        let clases = clasificar(&fr, &rangos);
        for (p, c) in fr.chunks_exact(3).zip(clases) {
            let hsv = bgr_a_hsv(p[0], p[1], p[2]);
            for (i, r) in rangos.iter().enumerate() {
                assert_eq!(c & (1 << i) != 0, en_rango(hsv, *r), "BGR {p:?} rango {i}");
            }
        }
    }

    #[test]
    fn el_cierre_no_cambia_lo_vacio_ni_lo_lleno() {
        let (m, w, h) = mascara(&["....", "####"]);
        assert_eq!(cierre_horizontal(&m, w, h, 5), m);
    }

    /// Paridad con `cv2.morphologyEx(.., MORPH_CLOSE, rect (k, 1))`:
    /// `LR_MORPH_OPENCV` es un JSON `[{"w","h","k","m": "0101…","r": "0101…"}]`.
    #[test]
    fn cierre_igual_que_opencv() {
        let Ok(ruta) = std::env::var("LR_MORPH_OPENCV") else { return };
        let casos: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
        for (n, c) in casos.iter().enumerate() {
            let (w, h) = (c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize);
            let k = c["k"].as_u64().unwrap() as usize;
            let bits = |s: &str| s.bytes().map(|b| b == b'1').collect::<Vec<bool>>();
            let m = bits(c["m"].as_str().unwrap());
            let r = bits(c["r"].as_str().unwrap());
            assert_eq!(cierre_horizontal(&m, w, h, k), r, "caso {n} ({w}x{h}, k={k})");
        }
        println!("{} cierres iguales", casos.len());
    }
}
