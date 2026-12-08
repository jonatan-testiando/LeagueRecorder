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
//! - [`resize_area`]: `cv2.resize(.., interpolation=INTER_AREA)` de 8 bits.
//! - [`resize_lineal`]: `cv2.resize(.., interpolation=INTER_LINEAR)` de 8 bits.
//! - [`erosion`] y [`dilatacion`]: `cv2.erode`/`cv2.dilate` de una máscara
//!   con un rectángulo; [`apertura`] es `morphologyEx(.., MORPH_OPEN, ..)`.
//! - [`contornos_externos`]: lo que da `cv2.boundingRect` de cada contorno de
//!   `cv2.findContours(.., RETR_EXTERNAL, ..)`, en su orden.
//! - [`leer_png`]: `cv2.imread(.., IMREAD_UNCHANGED)` de un PNG, con el crate
//!   `png` (el mismo que ya trae Tauri).
//!
//! Las usan [`crate::oleadas`], [`crate::barras`], [`crate::hud`] y
//! [`crate::minimap`].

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

/// `cv2.inRange`: los dos extremos entran. Es la definición que cumple
/// [`clasificar`].
#[inline(always)]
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

// ------------------------------------------------------------ erode / dilate / open

/// Una pasada de `erode` (`todos`) o `dilate` con una línea de `k` píxeles,
/// horizontal o vertical, y el ancla por defecto (`k / 2`): cada píxel mira
/// de `p - k/2` a `p - k/2 + k - 1` en ese eje (OpenCV no refleja el
/// elemento). Lo de fuera de la imagen no cuenta (el `BORDER_CONSTANT` por
/// defecto de la morfología). Se cuenta con sumas acumuladas: el coste no
/// depende de `k`.
fn ventana(m: &[bool], w: usize, h: usize, k: usize, horizontal: bool, todos: bool) -> Vec<bool> {
    let k = k.max(1);
    if k == 1 {
        return m[..w * h].to_vec();
    }
    let ancla = k / 2;
    // Largo de la línea, paso entre sus píxeles y cuántas hay.
    let (largo, paso, lineas, salto) = if horizontal { (w, 1, h, w) } else { (h, w, w, 1) };
    let mut out = vec![false; w * h];
    let mut acum = vec![0u32; largo + 1];
    for l in 0..lineas {
        let base = l * salto;
        for p in 0..largo {
            acum[p + 1] = acum[p] + m[base + p * paso] as u32;
        }
        for p in 0..largo {
            let lo = p.saturating_sub(ancla);
            let hi = (p + k - ancla).min(largo);
            let n = acum[hi] - acum[lo];
            out[base + p * paso] = if todos { n as usize == hi - lo } else { n > 0 };
        }
    }
    out
}

/// `cv2.erode(m, getStructuringElement(MORPH_RECT, (kw, kh)))` de una máscara:
/// el rectángulo es separable (el mínimo del rectángulo recortado es el de
/// las filas del de cada columna).
pub(crate) fn erosion(m: &[bool], w: usize, h: usize, kw: usize, kh: usize) -> Vec<bool> {
    ventana(&ventana(m, w, h, kw, true, true), w, h, kh, false, true)
}

/// `cv2.dilate(m, getStructuringElement(MORPH_RECT, (kw, kh)))` (o
/// `np.ones((kh, kw))`) de una máscara.
pub(crate) fn dilatacion(m: &[bool], w: usize, h: usize, kw: usize, kh: usize) -> Vec<bool> {
    ventana(&ventana(m, w, h, kw, true, false), w, h, kh, false, false)
}

/// `cv2.morphologyEx(m, MORPH_OPEN, getStructuringElement(MORPH_RECT, (kw,
/// kh)))`: `erode` y luego `dilate`, con el mismo elemento y ancla.
pub(crate) fn apertura(m: &[bool], w: usize, h: usize, kw: usize, kh: usize) -> Vec<bool> {
    dilatacion(&erosion(m, w, h, kw, kh), w, h, kw, kh)
}

// ------------------------------------------------------------ findContours

/// `cv2.boundingRect` de un contorno: `(x, y, ancho, alto)`.
pub(crate) type Caja = (i32, i32, i32, i32);

/// `[cv2.boundingRect(c) for c in cv2.findContours(m, RETR_EXTERNAL,
/// CHAIN_APPROX_SIMPLE)[0]]`, sin seguir los bordes.
///
/// No hace falta el algoritmo de Suzuki-Abe que usa OpenCV para lo que sale
/// de aquí:
///
/// - Cada contorno exterior es el borde exterior de una mancha 8-conexa (el
///   fondo va en 4-conectividad), y con `RETR_EXTERNAL` sólo salen las que
///   no están dentro del agujero de otra: las que tocan el fondo exterior,
///   que es la región 4-conexa de ceros unida al marco (OpenCV rodea la
///   imagen de un píxel a 0, así que una mancha en el borde también cuenta).
///   Una mancha dentro de un agujero está separada de ese fondo por la que
///   la rodea: una curva 8-conexa cerrada corta el fondo 4-conexo.
/// - El rectángulo del borde exterior es el de la mancha: el píxel más alto
///   (o más bajo, o de más a la izquierda o a la derecha) tiene fuera un
///   cero del fondo exterior, así que está en ese borde, y `CHAIN_APPROX_SIMPLE`
///   sólo quita puntos intermedios de tramos rectos, nunca los extremos.
/// - El orden: OpenCV encuentra cada borde exterior en el primer píxel de la
///   mancha en orden de barrido (el de su izquierda es 0) y devuelve la lista
///   al revés, del último encontrado al primero.
pub(crate) fn contornos_externos(m: &[bool], w: usize, h: usize) -> Vec<Caja> {
    let n = w * h;
    if n == 0 {
        return Vec::new();
    }
    // El fondo exterior: ceros 4-conexos con el marco.
    let mut fuera = vec![false; n];
    let mut pila: Vec<usize> = Vec::new();
    let sembrar = |i: usize, fuera: &mut Vec<bool>, pila: &mut Vec<usize>| {
        if !m[i] && !fuera[i] {
            fuera[i] = true;
            pila.push(i);
        }
    };
    for x in 0..w {
        sembrar(x, &mut fuera, &mut pila);
        sembrar((h - 1) * w + x, &mut fuera, &mut pila);
    }
    for y in 0..h {
        sembrar(y * w, &mut fuera, &mut pila);
        sembrar(y * w + w - 1, &mut fuera, &mut pila);
    }
    while let Some(i) = pila.pop() {
        let (x, y) = (i % w, i / w);
        if x > 0 {
            sembrar(i - 1, &mut fuera, &mut pila);
        }
        if x + 1 < w {
            sembrar(i + 1, &mut fuera, &mut pila);
        }
        if y > 0 {
            sembrar(i - w, &mut fuera, &mut pila);
        }
        if y + 1 < h {
            sembrar(i + w, &mut fuera, &mut pila);
        }
    }
    // Las manchas 8-conexas en orden de barrido de su primer píxel.
    let mut visto = vec![false; n];
    let mut out = Vec::new();
    for inicio in 0..n {
        if !m[inicio] || visto[inicio] {
            continue;
        }
        visto[inicio] = true;
        pila.push(inicio);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut externa = false;
        while let Some(i) = pila.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            if !externa {
                externa = x == 0
                    || y == 0
                    || x + 1 == w
                    || y + 1 == h
                    || fuera[i - 1]
                    || fuera[i + 1]
                    || fuera[i - w]
                    || fuera[i + w];
            }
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
        if externa {
            out.push((x0 as i32, y0 as i32, (x1 - x0 + 1) as i32, (y1 - y0 + 1) as i32));
        }
    }
    out.reverse();
    out
}

// ------------------------------------------------------------ cv2.resize INTER_AREA

/// `cvRound` y `saturate_cast<uchar>` de un `float`.
#[inline]
fn a_u8(v: f32) -> u8 {
    v.round_ties_even().clamp(0.0, 255.0) as u8
}

/// `cv2.resize(src, (dw, dh), interpolation=cv2.INTER_AREA)` de una imagen de
/// 8 bits `w × h` con `cn` canales intercalados, fila a fila.
///
/// Es lo que hace `cv::hal::resize` en OpenCV 4.13 (IPP no entra: para él
/// INTER_AREA es `ippSuper`, que sólo usa si se le deja no ser exacto):
///
/// - Reducir por un factor entero en los dos ejes: la media de cada bloque
///   (`resizeAreaFast_`), redondeada con `(a+b+c+d+2)>>2` si el factor es 2 y
///   con `suma * (1/área)` en `float` si no.
/// - Reducir en los dos ejes por otro factor: cada celda pesa lo que cubre,
///   con pesos y sumas en `float` (`computeResizeAreaTab` y
///   `ResizeArea_Invoker`).
/// - Ampliar en algún eje: la bilineal de punto fijo (11 bits) con los pesos
///   "de área" (`resizeGeneric_` con `area_mode`).
pub(crate) fn resize_area(src: &[u8], w: usize, h: usize, cn: usize, dw: usize, dh: usize) -> Vec<u8> {
    assert!(w > 0 && h > 0 && cn > 0 && dw > 0 && dh > 0 && src.len() >= w * h * cn);
    let (inv_x, inv_y) = (dw as f64 / w as f64, dh as f64 / h as f64);
    let (esc_x, esc_y) = (1.0 / inv_x, 1.0 / inv_y);
    let (ix, iy) = (esc_x.round_ties_even(), esc_y.round_ties_even());
    let entera = (esc_x - ix).abs() < f64::EPSILON && (esc_y - iy).abs() < f64::EPSILON;
    if esc_x >= 1.0 && esc_y >= 1.0 {
        if entera {
            area_entera(src, w, cn, dw, dh, ix as usize, iy as usize)
        } else {
            area_por_tablas(src, w, h, cn, (dw, dh), (esc_x, esc_y))
        }
    } else {
        area_bilineal(src, w, h, cn, (dw, dh), (esc_x, inv_x), (esc_y, inv_y))
    }
}

/// `resizeAreaFast_`: cada píxel es la media de un bloque `ex × ey`.
fn area_entera(src: &[u8], w: usize, cn: usize, dw: usize, dh: usize, ex: usize, ey: usize) -> Vec<u8> {
    let paso = w * cn;
    let rapido = ex == 2 && ey == 2 && matches!(cn, 1 | 3 | 4);
    let escala = 1.0f32 / (ex * ey) as f32;
    let mut out = vec![0u8; dw * dh * cn];
    for dy in 0..dh {
        for dx in 0..dw {
            for c in 0..cn {
                let mut suma = 0i32;
                for sy in 0..ey {
                    for sx in 0..ex {
                        suma += src[(dy * ey + sy) * paso + (dx * ex + sx) * cn + c] as i32;
                    }
                }
                out[(dy * dw + dx) * cn + c] = if rapido { ((suma + 2) >> 2) as u8 } else { a_u8(suma as f32 * escala) };
            }
        }
    }
    out
}

/// `computeResizeAreaTab`: `(origen, destino, peso)` de cada trozo de celda,
/// destino a destino. `origen` y `destino` ya van multiplicados por `cn`.
fn tabla_area(ssize: usize, dsize: usize, cn: usize, escala: f64) -> Vec<(usize, usize, f32)> {
    let mut t = Vec::new();
    for dx in 0..dsize {
        let fsx1 = dx as f64 * escala;
        let fsx2 = fsx1 + escala;
        let celda = escala.min(ssize as f64 - fsx1);
        let sx2 = (fsx2.floor() as i64).min(ssize as i64 - 1);
        let sx1 = (fsx1.ceil() as i64).min(sx2);
        if sx1 as f64 - fsx1 > 1e-3 {
            t.push(((sx1 - 1) as usize * cn, dx * cn, ((sx1 as f64 - fsx1) / celda) as f32));
        }
        for sx in sx1..sx2 {
            t.push((sx as usize * cn, dx * cn, (1.0 / celda) as f32));
        }
        if fsx2 - sx2 as f64 > 1e-3 {
            t.push((sx2 as usize * cn, dx * cn, ((fsx2 - sx2 as f64).min(1.0).min(celda) / celda) as f32));
        }
    }
    t
}

/// `ResizeArea_Invoker<uchar, float>`: cada fila de origen se reparte en
/// `buf` con los pesos horizontales, y las filas de un mismo destino se suman
/// con los verticales; sin FMA (OpenCV compila esto para SSE3).
fn area_por_tablas(src: &[u8], w: usize, h: usize, cn: usize, (dw, dh): (usize, usize), (esc_x, esc_y): (f64, f64)) -> Vec<u8> {
    let xt = tabla_area(w, dw, cn, esc_x);
    let yt = tabla_area(h, dh, 1, esc_y);
    let ancho = dw * cn;
    let mut out = vec![0u8; ancho * dh];
    let (mut suma, mut buf) = (vec![0f32; ancho], vec![0f32; ancho]);
    let guardar = |suma: &[f32], out: &mut [u8], dy: usize| {
        for (o, s) in out[dy * ancho..(dy + 1) * ancho].iter_mut().zip(suma) {
            *o = a_u8(*s);
        }
    };
    let mut antes = yt[0].1;
    for &(sy, dy, beta) in &yt {
        buf.fill(0.0);
        let fila = &src[sy * w * cn..(sy + 1) * w * cn];
        for &(si, di, alfa) in &xt {
            for c in 0..cn {
                buf[di + c] += fila[si + c] as f32 * alfa;
            }
        }
        if dy != antes {
            guardar(&suma, &mut out, antes);
            for (s, b) in suma.iter_mut().zip(&buf) {
                *s = beta * b;
            }
            antes = dy;
        } else {
            for (s, b) in suma.iter_mut().zip(&buf) {
                *s += beta * b;
            }
        }
    }
    guardar(&suma, &mut out, antes);
    out
}

/// La bilineal de punto fijo de `resizeGeneric_` con los pesos de INTER_AREA.
fn area_bilineal(
    src: &[u8],
    w: usize,
    h: usize,
    cn: usize,
    (dw, dh): (usize, usize),
    (esc_x, inv_x): (f64, f64),
    (esc_y, inv_y): (f64, f64),
) -> Vec<u8> {
    // `sx = floor(dx·escala)`, `fx = (dx+1) - (sx+1)·inv`, y de ahí su parte
    // fraccionaria (o 0 si no es positivo).
    let celda = |d: usize, esc: f64, inv: f64| -> (i64, f32) {
        let s = (d as f64 * esc).floor() as i64;
        let f = ((d + 1) as f64 - (s + 1) as f64 * inv) as f32;
        (s, if f <= 0.0 { 0.0 } else { f - f.floor() })
    };
    bilineal_fija(src, w, h, cn, (dw, dh), |d| celda(d, esc_x, inv_x), |d| celda(d, esc_y, inv_y))
}

/// `cv2.resize(src, (dw, dh), interpolation=cv2.INTER_LINEAR)` de una imagen
/// de 8 bits `w × h` con `cn` canales intercalados.
///
/// Lo de `cv::hal::resize` en OpenCV 4.13 (IPP no entra: su bilineal de 8
/// bits no es exacta y OpenCV sólo la usa si se le deja):
///
/// - Mismo tamaño: una copia.
/// - Reducir justo a la mitad en los dos ejes: es INTER_AREA por bloques
///   (`resizeAreaFast_`).
/// - El resto: la bilineal de punto fijo de `resizeGeneric_`, con
///   `fx = (dx + 0,5)·escala − 0,5` en `float`.
pub(crate) fn resize_lineal(src: &[u8], w: usize, h: usize, cn: usize, dw: usize, dh: usize) -> Vec<u8> {
    assert!(w > 0 && h > 0 && cn > 0 && dw > 0 && dh > 0 && src.len() >= w * h * cn);
    if (w, h) == (dw, dh) {
        return src[..w * h * cn].to_vec();
    }
    let (esc_x, esc_y) = (1.0 / (dw as f64 / w as f64), 1.0 / (dh as f64 / h as f64));
    let entera = |e: f64| (e - e.round_ties_even()).abs() < f64::EPSILON && e.round_ties_even() == 2.0;
    if entera(esc_x) && entera(esc_y) {
        return area_entera(src, w, cn, dw, dh, 2, 2);
    }
    let celda = |d: usize, esc: f64| -> (i64, f32) {
        let f = ((d as f64 + 0.5) * esc - 0.5) as f32;
        let s = f.floor();
        (s as i64, f - s)
    };
    bilineal_fija(src, w, h, cn, (dw, dh), |d| celda(d, esc_x), |d| celda(d, esc_y))
}

/// La bilineal de punto fijo de `resizeGeneric_`, con la celda de origen
/// `(s, f)` de cada columna y fila de destino: `HResizeLinear<uchar, int,
/// short, 2048>` y `VResizeLinear` con su redondeo (`((b0·(S0>>4))>>16) +
/// ((b1·(S1>>4))>>16) + 2) >> 2`, saturado).
fn bilineal_fija(
    src: &[u8],
    w: usize,
    h: usize,
    cn: usize,
    (dw, dh): (usize, usize),
    celda_x: impl Fn(usize) -> (i64, f32),
    celda_y: impl Fn(usize) -> (i64, f32),
) -> Vec<u8> {
    const UNO: i32 = 2048;
    let pesos = |f: f32| ((1.0f32 - f) * UNO as f32).round_ties_even() as i32;
    let peso1 = |f: f32| (f * UNO as f32).round_ties_even() as i32;
    let mut xmax = dw;
    let mut xs = Vec::with_capacity(dw);
    for dx in 0..dw {
        let (mut sx, mut fx) = celda_x(dx);
        if sx < 0 {
            fx = 0.0;
            sx = 0;
        }
        if sx + 1 >= w as i64 {
            xmax = xmax.min(dx);
            if sx >= w as i64 - 1 {
                fx = 0.0;
                sx = w as i64 - 1;
            }
        }
        xs.push((sx as usize, pesos(fx), peso1(fx)));
    }
    let horizontal = |sy: usize| -> Vec<i32> {
        let fila = &src[sy * w * cn..(sy + 1) * w * cn];
        let mut d = vec![0i32; dw * cn];
        for (dx, &(sx, a0, a1)) in xs.iter().enumerate() {
            for c in 0..cn {
                d[dx * cn + c] = if dx < xmax {
                    fila[sx * cn + c] as i32 * a0 + fila[(sx + 1) * cn + c] as i32 * a1
                } else {
                    fila[sx * cn + c] as i32 * UNO
                };
            }
        }
        d
    };
    let fila_valida = |s: i64| s.clamp(0, h as i64 - 1) as usize;
    let mut out = vec![0u8; dw * dh * cn];
    for dy in 0..dh {
        let (sy, fy) = celda_y(dy);
        let (b0, b1) = (pesos(fy), peso1(fy));
        let (r0, r1) = (horizontal(fila_valida(sy)), horizontal(fila_valida(sy + 1)));
        for (i, o) in out[dy * dw * cn..(dy + 1) * dw * cn].iter_mut().enumerate() {
            let v = ((b0 * (r0[i] >> 4)) >> 16) + ((b1 * (r1[i] >> 4)) >> 16) + 2;
            *o = (v >> 2).clamp(0, 255) as u8;
        }
    }
    out
}

// ------------------------------------------------------------ PNG

/// Una imagen como la da `cv2.imread(f, cv2.IMREAD_UNCHANGED)`: `canales` 1
/// (gris), 3 (BGR) o 4 (BGRA), fila a fila, 8 bits por muestra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Imagen {
    pub(crate) ancho: usize,
    pub(crate) alto: usize,
    pub(crate) canales: usize,
    pub(crate) datos: Vec<u8>,
}

/// Lee un PNG (con el crate `png`) como `cv2.imread(.., IMREAD_UNCHANGED)`:
/// gris a un canal (su tRNS no cuenta), color y paleta a BGR, y a BGRA si
/// traen alfa o tRNS; gris con alfa, a BGRA con el gris repetido. Los grises
/// de 1, 2 o 4 bits se estiran a 0-255 y las paletas se expanden.
///
/// Los de 16 bits se bajan a 8 (cv2 los daría de 16): un icono así se compara
/// igual porque su rasgo no depende de la escala, salvo con alfa, donde el
/// script desbordaba `uint8`. Los de CommunityDragon son todos de 8 bits.
pub(crate) fn leer_png(f: &[u8]) -> Option<Imagen> {
    use png::ColorType;
    let mut d = png::Decoder::new(f);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().ok()?;
    let original = r.info().color_type;
    let mut buf = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let (ancho, alto) = (info.width as usize, info.height as usize);
    let (canales, datos) = match (original, info.color_type) {
        (ColorType::Grayscale, ColorType::Grayscale) => (1, buf),
        (ColorType::Grayscale, ColorType::GrayscaleAlpha) => (1, buf.chunks_exact(2).map(|p| p[0]).collect()),
        (_, ColorType::GrayscaleAlpha) => (4, buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect()),
        (_, ColorType::Rgb) => (3, buf.chunks_exact(3).flat_map(|p| [p[2], p[1], p[0]]).collect()),
        (_, ColorType::Rgba) => (4, buf.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()),
        _ => return None,
    };
    Some(Imagen { ancho, alto, canales, datos })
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

    /// Los bytes del generador lineal congruente con que se hicieron las
    /// imágenes de prueba en Python (`x = x·1103515245 + 12345 mod 2³¹`).
    fn lcg(n: usize, semilla: u64) -> Vec<u8> {
        let mut x = semilla;
        (0..n)
            .map(|_| {
                x = (x * 1103515245 + 12345) % (1 << 31);
                ((x >> 16) & 255) as u8
            })
            .collect()
    }

    fn fnv(v: &[u8]) -> u64 {
        v.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
    }

    enum Salida {
        Toda(&'static [u8]),
        /// FNV-1a de toda la salida y sus primeros 6 bytes.
        Huella(u64, [u8; 6]),
    }

    /// `cv2.resize(a, (dw, dh), interpolation=cv2.INTER_AREA)` con OpenCV 4.13
    /// sobre imágenes de 3 canales del generador (semilla `w·1000 + h`): cada
    /// camino (factor entero 2, entero 3, entero en un eje, reducir con
    /// tablas, ampliar, mezclado) y los tamaños de los recortes del HUD.
    #[test]
    fn resize_area_como_opencv() {
        let casos: [(usize, usize, usize, usize, Salida); 14] = [
            (7, 5, 3, 2, Salida::Toda(&[100, 130, 118, 110, 80, 138, 106, 102, 109, 100, 166, 107, 132, 120, 141, 135, 124, 129])),
            (4, 6, 2, 3, Salida::Toda(&[56, 131, 91, 98, 93, 140, 122, 123, 106, 195, 173, 129, 128, 61, 206, 64, 88, 93])),
            (6, 6, 2, 2, Salida::Toda(&[126, 123, 132, 108, 116, 162, 113, 115, 121, 116, 123, 144])),
            (
                6,
                4,
                3,
                4,
                Salida::Toda(&[
                    212, 82, 232, 64, 168, 27, 90, 159, 146, 211, 72, 58, 53, 196, 164, 136, 162, 60, 52, 76, 68, 233, 134, 156, 178, 157, 51,
                    133, 94, 78, 221, 124, 218, 81, 84, 126,
                ]),
            ),
            (
                3,
                2,
                5,
                4,
                Salida::Toda(&[
                    115, 162, 123, 126, 189, 167, 147, 243, 254, 217, 236, 201, 252, 232, 175, 115, 162, 123, 126, 189, 167, 147, 243, 254, 217,
                    236, 201, 252, 232, 175, 135, 193, 239, 100, 172, 201, 30, 130, 126, 65, 195, 127, 82, 228, 128, 135, 193, 239, 100, 172,
                    201, 30, 130, 126, 65, 195, 127, 82, 228, 128,
                ]),
            ),
            (
                5,
                3,
                3,
                6,
                Salida::Toda(&[
                    112, 154, 75, 180, 60, 64, 28, 124, 16, 112, 154, 75, 180, 60, 64, 28, 124, 16, 3, 64, 146, 38, 160, 68, 152, 156, 116, 3,
                    64, 146, 38, 160, 68, 152, 156, 116, 158, 196, 52, 182, 200, 38, 119, 89, 161, 158, 196, 52, 182, 200, 38, 119, 89, 161,
                ]),
            ),
            (29, 29, 24, 24, Salida::Huella(0x0429e440f67f71f1, [182, 55, 229, 71, 51, 191])),
            (64, 64, 24, 24, Salida::Huella(0x9b576283bc598017, [66, 103, 136, 107, 128, 148])),
            (21, 21, 24, 24, Salida::Huella(0xfe352d9e48027355, [149, 189, 180, 203, 43, 82])),
            (20, 21, 24, 24, Salida::Huella(0x2336ff880e15705d, [243, 146, 139, 141, 43, 139])),
            (48, 48, 24, 24, Salida::Huella(0x1a467651531544a9, [177, 104, 124, 176, 155, 95])),
            (33, 29, 24, 24, Salida::Huella(0xf30a2270602d7819, [132, 165, 154, 147, 158, 201])),
            (25, 20, 24, 24, Salida::Huella(0x8544437eeef72aff, [89, 196, 213, 79, 124, 78])),
            (24, 24, 24, 24, Salida::Huella(0xdc4b782f68b58d91, [207, 38, 169, 9, 253, 254])),
        ];
        for (w, h, dw, dh, esperado) in casos {
            let src = lcg(w * h * 3, (w * 1000 + h) as u64);
            let r = resize_area(&src, w, h, 3, dw, dh);
            match esperado {
                Salida::Toda(v) => assert_eq!(r, v, "{w}x{h} -> {dw}x{dh}"),
                Salida::Huella(f, inicio) => {
                    assert_eq!(r[..6], inicio, "{w}x{h} -> {dw}x{dh}");
                    assert_eq!(fnv(&r), f, "{w}x{h} -> {dw}x{dh}");
                }
            }
        }
    }

    /// `cv2.resize(a, (dw, dh), interpolation=cv2.INTER_LINEAR)` con OpenCV
    /// 4.13 sobre las mismas imágenes que [`resize_area_como_opencv`]:
    /// reducir, ampliar, mezclado, un eje de un píxel, la mitad justa (que
    /// OpenCV hace por área), el mismo tamaño y los recortes del minimapa en
    /// 1440p (532×504 → 416×394) y 1080p (398×378 → 416×395).
    #[test]
    fn resize_lineal_como_opencv() {
        let casos: [(usize, usize, usize, usize, Salida); 11] = [
            (7, 5, 3, 2, Salida::Toda(&[82, 107, 107, 123, 25, 177, 147, 70, 94, 133, 104, 59, 101, 98, 117, 152, 141, 169])),
            (4, 3, 9, 5, Salida::Huella(0x69d25073af2fb56b, [220, 112, 33, 225, 118, 52])),
            (
                5,
                3,
                7,
                2,
                Salida::Toda(&[
                    95, 138, 105, 80, 129, 87, 96, 109, 71, 163, 76, 63, 125, 72, 27, 73, 114, 33, 25, 173, 59, 168, 158, 49, 98, 165, 87, 82,
                    177, 91, 171, 195, 28, 195, 114, 140, 149, 99, 160, 77, 121, 125,
                ]),
            ),
            (
                3,
                5,
                2,
                8,
                Salida::Toda(&[
                    190, 157, 220, 158, 150, 154, 186, 126, 169, 154, 148, 115, 181, 95, 106, 149, 148, 71, 183, 185, 128, 163, 185, 143, 131,
                    170, 158, 148, 159, 163, 24, 50, 198, 103, 68, 131, 67, 119, 93, 79, 119, 119, 109, 182, 8, 64, 166, 112,
                ]),
            ),
            (10, 10, 5, 5, Salida::Huella(0x98408a390d1edaf8, [102, 170, 162, 102, 131, 68])),
            (
                8,
                6,
                4,
                3,
                Salida::Toda(&[
                    124, 94, 99, 87, 143, 93, 136, 100, 89, 154, 140, 78, 115, 97, 117, 109, 85, 121, 47, 87, 179, 147, 92, 100, 147, 86, 129,
                    129, 102, 150, 191, 160, 111, 140, 118, 178,
                ]),
            ),
            (1, 4, 3, 2, Salida::Toda(&[205, 97, 54, 205, 97, 54, 205, 97, 54, 118, 161, 61, 118, 161, 61, 118, 161, 61])),
            (532, 504, 416, 394, Salida::Huella(0x23bca64b25d7453d, [177, 163, 48, 104, 199, 103])),
            (398, 378, 416, 395, Salida::Huella(0xcc04a8bdd61a6533, [55, 15, 161, 191, 49, 244])),
            (416, 394, 416, 394, Salida::Huella(0x3b6ed3f92cc503e7, [6, 66, 97, 247, 110, 170])),
            (640, 600, 416, 390, Salida::Huella(0x72d4ed389cb539ca, [129, 147, 132, 96, 40, 125])),
        ];
        for (w, h, dw, dh, esperado) in casos {
            let src = lcg(w * h * 3, (w * 1000 + h) as u64);
            let r = resize_lineal(&src, w, h, 3, dw, dh);
            match esperado {
                Salida::Toda(v) => assert_eq!(r, v, "{w}x{h} -> {dw}x{dh}"),
                Salida::Huella(f, inicio) => {
                    assert_eq!(r[..6], inicio, "{w}x{h} -> {dw}x{dh}");
                    assert_eq!(fnv(&r), f, "{w}x{h} -> {dw}x{dh}");
                }
            }
        }
    }

    /// `erode`/`dilate` tal cual los define OpenCV, píxel a píxel: la ventana
    /// del rectángulo con su ancla, recortada a la imagen.
    fn morfologia_de_referencia(m: &[bool], w: usize, h: usize, kw: usize, kh: usize, todos: bool) -> Vec<bool> {
        let (ax, ay) = (kw as i64 / 2, kh as i64 / 2);
        (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as i64, (i / w) as i64);
                let mut v = (y - ay..y - ay + kh as i64)
                    .flat_map(|yy| (x - ax..x - ax + kw as i64).map(move |xx| (xx, yy)))
                    .filter(|&(xx, yy)| xx >= 0 && yy >= 0 && xx < w as i64 && yy < h as i64)
                    .map(|(xx, yy)| m[yy as usize * w + xx as usize]);
                if todos { v.all(|b| b) } else { v.any(|b| b) }
            })
            .collect()
    }

    #[test]
    fn erosion_y_dilatacion_son_las_de_la_definicion() {
        for (n, (m, w, h)) in aleatorias().into_iter().enumerate() {
            for (kw, kh) in [(1, 1), (3, 3), (4, 1), (10, 1), (1, 8), (1, 5), (2, 3)] {
                assert_eq!(erosion(&m, w, h, kw, kh), morfologia_de_referencia(&m, w, h, kw, kh, true), "erode {n} {kw}x{kh}");
                assert_eq!(dilatacion(&m, w, h, kw, kh), morfologia_de_referencia(&m, w, h, kw, kh, false), "dilate {n} {kw}x{kh}");
                let e = morfologia_de_referencia(&m, w, h, kw, kh, true);
                assert_eq!(apertura(&m, w, h, kw, kh), morfologia_de_referencia(&e, w, h, kw, kh, false), "open {n} {kw}x{kh}");
            }
        }
    }

    /// Resultados apuntados de `cv2.findContours(.., RETR_EXTERNAL,
    /// CHAIN_APPROX_SIMPLE)` + `boundingRect` (OpenCV 4.13): del último
    /// encontrado al primero, sin la mancha dentro del aro, y las que sólo se
    /// tocan en diagonal juntas.
    #[test]
    fn contornos_externos_como_opencv() {
        let mut m = vec![false; 40 * 40];
        let mut pinta = |x0: usize, x1: usize, y0: usize, y1: usize, v: bool| {
            for y in y0..y1 {
                for x in x0..x1 {
                    m[y * 40 + x] = v;
                }
            }
        };
        pinta(30, 35, 2, 5, true);
        pinta(2, 6, 2, 5, true);
        pinta(10, 15, 20, 25, true);
        pinta(1, 4, 35, 38, true);
        pinta(30, 38, 35, 38, true);
        pinta(20, 30, 10, 20, true);
        pinta(22, 28, 12, 18, false);
        pinta(24, 26, 14, 16, true);
        assert_eq!(
            contornos_externos(&m, 40, 40),
            [(30, 35, 8, 3), (1, 35, 3, 3), (10, 20, 5, 5), (20, 10, 10, 10), (30, 2, 5, 3), (2, 2, 4, 3)]
        );
        let (m, w, h) = mascara(&["#....#", ".#....", "......", "......", "......", ".....#"]);
        assert_eq!(contornos_externos(&m, w, h), [(5, 5, 1, 1), (5, 0, 1, 1), (0, 0, 2, 2)]);
        assert_eq!(contornos_externos(&[], 0, 0), []);
    }

    /// Paridad con `cv2.findContours` + `boundingRect`: `LR_CONTORNOS_OPENCV`
    /// es un JSON `[{"w","h","m": "0101…","r": [[x, y, w, h], …]}]`.
    #[test]
    fn contornos_igual_que_opencv() {
        let Ok(ruta) = std::env::var("LR_CONTORNOS_OPENCV") else { return };
        let casos: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
        for (n, c) in casos.iter().enumerate() {
            let (w, h) = (c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize);
            let m: Vec<bool> = c["m"].as_str().unwrap().bytes().map(|b| b == b'1').collect();
            let r: Vec<Caja> = serde_json::from_value(c["r"].clone()).unwrap();
            assert_eq!(contornos_externos(&m, w, h), r, "caso {n} ({w}x{h})");
        }
        println!("{} casos iguales", casos.len());
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// PNG hechos a mano (con zlib) y lo que da `cv2.imdecode(..,
    /// IMREAD_UNCHANGED)`: cada tipo de color, profundidades de 1 y 4 bits,
    /// tRNS en gris (se ignora), color y paleta, los cinco filtros, Adam7,
    /// bloques DEFLATE guardados, fijos y dinámicos, y IDAT partido.
    #[test]
    fn png_como_cv2() {
        let casos: [(&str, &str, usize, usize, usize, &str); 6] = [
        ("gris1", "89504e470d0a1a0a0000000d4948445200000005000000030100000000734df855000000074944415478da63c860f06059c6fa900000000749444154280000035601219af2702c0000000049454e44ae426082", 5, 3, 1, "00ffff00ff00ff0000ff00ffffff00"),
        ("gris4_trns", "89504e470d0a1a0a0000000d4948445200000005000000030400000000bbad77250000000274524e530003ef9a9c820000000a4944415478da63c899a4c0e027ac8024bad00000000a49444154c050a26a0000108e02695068b9940000000049454e44ae426082", 5, 3, 1, "66cc99222244ee1133227744225533"),
        ("rgb_trns", "89504e470d0a1a0a0000000d4948445200000005000000030802000000d45452af0000000674524e5300ce002400fcb3cc01200000001d4944415478da013000cfff006c4e74921325222e31a1cd13be12ed00426966ce249e15a2020000001e49444154fc23d7da8d2097616a0600956ec28ad403136828d4571e3c5deebf601339e444b9dd0000000049454e44ae426082", 5, 3, 4, "744e6cff251392ff312e22ff13cda1ffed12beff666942fffc24ce00dad723ff97208dff066a61ffc26e95ff03d48aff286813ff1e57d4ffee5d3cff"),
        ("paleta4_trns", "89504e470d0a1a0a0000000d4948445200000005000000030403000000a918d8cb00000030504c5445b0bda4e809554ceb0ed36c786870aa219dbf8af64163789fdc91943c9a493ffdb5536980a3fc99eeff8eb9d43790a7c1e87862f40000000474524e530080ff075fe615cb0000000a4944415478da63c8515dc0e0a7748b30d6880000000a4944415480a1444f000014380314ee7b7a050000000049454e44ae426082", 5, 3, 4, "41f68aff99fca3ff0eeb4cffbf9d21ffb5fd3fffaa7068ff37d4b9ff0eeb4cff0eeb4cff99fca3ff9f7863ffaa7068ff0eeb4cff37d4b9ff5509e880"),
        ("gris_alfa", "89504e470d0a1a0a0000000d4948445200000005000000030804000000f13f0d73000000154944415478da63caf12b9924acaaa467b89025f1e8c72395067987134c0000001549444154352aa9cd4cfa02922716dcd3fb3de71100c3ee0d7402d4f0c70000000049454e44ae426082", 5, 3, 4, "6c6c6c4e74747492131313252222222e313131a1cdcdcd13bebebe12ededed4269696966cecece24fcfcfc23d7d7d7da8d8d8d20979797616a6a6a06"),
        ("rgba_adam7", "89504e470d0a1a0a0000000d4948445200000009000000070806000001ad9c57f60000000374455874610062dc49a23b00000115494441547801010a01f5fe0053c37d78321253fe00244cbba000b2fb421612a7fa7c498fa1b000482f6d4674fa8cb1012854680cefb58d7d0026aad87ca65a4a4e3c011a16445b1a38049de8f801f6b3385464047b36e13a7fd2d2652cca21fd4dfd008eb44db73d19e570e358fc78955cafb501d6167511b009dc428ea703a80dccaff002c9e166149c57b5dc430d7495c92093be0330b417fea302edbcb400b99747890b460093d1232c45ed4ce9c9990d7dffdc013051552c63a0b0c76deee4cc36d032409691dd436b01fa4a73a435b2fa4fe97157ce4ab899e23b9442d80b0b1c6233e302481c59972fd7eb0d5b02bb2a7d5278caa75722491bcc3815536b8f17dd2ad32ee6b10ab1aee613f00e6422b3f8fd1f7e79ee78cac2280000000049454e44ae426082", 9, 7, 4, "7dc353784db48eb76d2f4846e5193d70bb4c24a0fc58e3788cfa74b1af5c95b5531232fe23d1932c4ced45e90d99c97d01dcff302c555163c7b0a06dcce4ee364032d09643dd916bd8aa267c7516d6114a5aa64e511f86531a013c1654c614fb1a5b4438039221ebe89d04f8734afaa46dfc2ff3c46d18c15d2562a39fb99d7bbbc4a8ddbda7db255400f75461ebceaf42fbb216dbf79f256854280c0676222ffaa7127cc8d35790f509178996b2eaa9a18f49b0f074b5f614c6a74adfb63a8db03a9a0e7cd02ca5a1f27b8e6b58e50b62f00ab8599ef0ac38b3f654842f7f10b3b75a8a3254f3db32f13b5c3693594c5e560d26712be8c0ab532e23"),
        ];
        for (nombre, png, ancho, alto, canales, datos) in casos {
            let im = leer_png(&hex(png)).unwrap_or_else(|| panic!("{nombre}: no se lee"));
            assert_eq!(im, Imagen { ancho, alto, canales, datos: hex(datos) }, "{nombre}");
        }
        // Un PNG cortado (descarga a medias) no se lee. Un CRC roto en un bloque
        // auxiliar sí: el crate `png` es más tolerante que cv2 ahí, y un icono
        // así solo puede dar un parecido peor, nunca uno inventado.
        let entero = hex(casos[2].1);
        assert_eq!(leer_png(&entero[..entero.len() / 2]), None);
        assert_eq!(leer_png(b"no es un png"), None);
    }

}
