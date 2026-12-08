//! Las piezas de OpenCV que usaban los scripts de Python, hechas a mano con
//! su misma aritmética: lo que sale de aquí es bit a bit lo que daba `cv2`
//! (comprobado contra OpenCV 4.13, el del runtime empaquetado).
//!
//! - [`bgr_a_hsv`]: `cv2.cvtColor(.., COLOR_BGR2HSV)` de 8 bits.
//! - [`en_rango`]: `cv2.inRange`.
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

/// Una imagen BGR entera en HSV, píxel a píxel con [`bgr_a_hsv`].
pub(crate) fn imagen_a_hsv(fr: &[u8]) -> Vec<Hsv> {
    fr.chunks_exact(3).map(|p| bgr_a_hsv(p[0], p[1], p[2])).collect()
}

/// `cv2.inRange`: los dos extremos entran.
pub(crate) fn en_rango(p: Hsv, (lo, hi): (Hsv, Hsv)) -> bool {
    (0..3).all(|i| lo[i] <= p[i] && p[i] <= hi[i])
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
pub(crate) fn componentes(m: &[bool], w: usize, h: usize) -> Vec<Componente> {
    let mut visto = vec![false; w * h];
    let mut pila = Vec::new();
    let mut out: Vec<(usize, Componente)> = Vec::new();
    let bloques_fila = w.div_ceil(2);
    for inicio in 0..w * h {
        if !m[inicio] || visto[inicio] {
            continue;
        }
        visto[inicio] = true;
        pila.push(inicio);
        let (mut x0, mut y0, mut x1, mut y1, mut area, mut bloque) = (w, h, 0, 0, 0, usize::MAX);
        while let Some(i) = pila.pop() {
            let (x, y) = (i % w, i / w);
            area += 1;
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            bloque = bloque.min((y / 2) * bloques_fila + x / 2);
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
        let c = Componente {
            x: x0 as i32,
            y: y0 as i32,
            ancho: (x1 - x0 + 1) as i32,
            alto: (y1 - y0 + 1) as i32,
            area,
        };
        out.push((bloque, c));
    }
    out.sort_by_key(|(b, _)| *b);
    out.into_iter().map(|(_, c)| c).collect()
}

/// Una pasada de `dilate` (`todos = false`) o `erode` (`todos = true`) con un
/// rectángulo `ancho × 1` y el ancla por defecto (`ancho / 2`): cada píxel
/// mira de `x - ancho/2` a `x - ancho/2 + ancho - 1`. Fuera de la imagen no
/// cuenta: es el borde por defecto de OpenCV (`BORDER_CONSTANT` con el valor
/// que no cambia el resultado, el mínimo al dilatar y el máximo al erosionar).
fn pasada_horizontal(m: &[bool], w: usize, h: usize, ancho: usize, todos: bool) -> Vec<bool> {
    let ancla = ancho / 2;
    let mut out = vec![false; w * h];
    let mut acum = vec![0usize; w + 1];
    for y in 0..h {
        let fila = &m[y * w..(y + 1) * w];
        for x in 0..w {
            acum[x + 1] = acum[x] + fila[x] as usize;
        }
        for x in 0..w {
            let a = x.saturating_sub(ancla);
            let b = (x + ancho - ancla).min(w);
            let n = acum[b] - acum[a];
            out[y * w + x] = if todos { n == b - a } else { n > 0 };
        }
    }
    out
}

/// `cv2.morphologyEx(m, MORPH_CLOSE, getStructuringElement(MORPH_RECT,
/// (ancho, 1)))` sobre una máscara binaria: `dilate` y luego `erode`, una
/// iteración cada uno, con el mismo elemento y ancla.
pub(crate) fn cierre_horizontal(m: &[bool], w: usize, h: usize, ancho: usize) -> Vec<bool> {
    let ancho = ancho.max(1);
    let d = pasada_horizontal(m, w, h, ancho, false);
    pasada_horizontal(&d, w, h, ancho, true)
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
