/**
 * Traducción de la interfaz.
 *
 * La clave es la propia cadena en inglés, no un identificador inventado
 * (`t("Library")`, no `t("nav.library")`). Tres razones:
 *
 *  - No hay que mantener un catálogo de claves en paralelo al texto.
 *  - Si falta una traducción se ve el inglés, no una clave rota. La app nunca
 *    queda visiblemente a medias mientras se traduce.
 *  - Leer el código sigue diciendo qué pone en pantalla.
 *
 * El precio es que cambiar el texto en inglés huérfana su traducción. Con dos
 * idiomas y una app de este tamaño, sale a cuenta.
 */

import general from "./i18n/es/general";
import biblioteca from "./i18n/es/biblioteca";
import hoy from "./i18n/es/hoy";
import patrones from "./i18n/es/patrones";
import revisionAjustes from "./i18n/es/revisionAjustes";
import procesadoVideo from "./i18n/es/procesadoVideo";
import inspector from "./i18n/es/inspector";
import erroresClips from "./i18n/es/erroresClips";
import entrenamiento from "./i18n/es/entrenamiento";
import reproductorQuiz from "./i18n/es/reproductorQuiz";
import riot from "./i18n/es/riot";
import galerias from "./i18n/es/galerias";
import reproductor from "./i18n/es/reproductor";
import ajustesGrabacion from "./i18n/es/ajustesGrabacion";
import hoyOnboarding from "./i18n/es/hoyOnboarding";
import baremosCopia from "./i18n/es/baremosCopia";
import mano from "./i18n/es/mano";
import rediseno202609 from "./i18n/es/rediseno202609";
import postPartida from "./i18n/es/postPartida";
import jungla from "./i18n/es/jungla";
import golpesOleadas from "./i18n/es/golpesOleadas";
import mapaPartidaImpacto from "./i18n/es/mapaPartidaImpacto";
import ritmo from "./i18n/es/ritmo";
import estadoPartida from "./i18n/es/estadoPartida";
import champSelect from "./i18n/es/champSelect";
import clics from "./i18n/es/clics";


export type Language = "en" | "es";

export const LANGUAGES: { code: Language; label: string }[] = [
  { code: "en", label: "English" },
  { code: "es", label: "Español" },
];

/**
 * Diccionario español. Solo hace falta este: el inglés es la clave.
 */
const ES: Record<string, string> = {
  // Las partes van en el orden del diccionario original: si una clave se
  // repitiera, gana la última, igual que antes.
  ...general,
  ...biblioteca,
  ...hoy,
  ...patrones,
  ...revisionAjustes,
  ...procesadoVideo,
  ...inspector,
  ...erroresClips,
  ...entrenamiento,
  ...reproductorQuiz,
  ...riot,
  ...galerias,
  ...reproductor,
  ...ajustesGrabacion,
  ...hoyOnboarding,
  ...baremosCopia,
  ...mano,
  ...rediseno202609,
  ...postPartida,
  ...jungla,
  ...golpesOleadas,
  ...mapaPartidaImpacto,
  ...ritmo,
  ...estadoPartida,
  ...champSelect,
  ...clics,
};

const DICTS: Record<Language, Record<string, string>> = {
  en: {},
  es: ES,
};

/**
 * Traduce. Si no hay entrada, devuelve la propia clave, que ya es el inglés.
 *
 * `vars` interpola `{nombre}`: `t("{n} games", { n: 19 })`.
 */
export function translate(
  key: string,
  lang: Language,
  vars?: Record<string, string | number>
): string {
  let out = DICTS[lang][key] ?? key;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      out = out.split(`{${k}}`).join(String(v));
    }
  }
  // En español el % va separado de la cifra (RAE) y con espacio duro para que
  // no se parta la línea entre los dos. Se hace aquí y no en cada cadena: había
  // «50 %» en Hoy y «2,9%» en el Coach para el mismo tipo de cifra.
  if (lang === "es") out = out.replace(PCT_PEGADO, "$1 %");
  return out;
}

const PCT_PEGADO = /(\d)[   ]?%/g;

