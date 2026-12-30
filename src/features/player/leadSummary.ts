/**
 * Lo que pasó en una curva de ventaja, para decirlo con palabras.
 *
 * Quien no pasa el ratón por la gráfica (o no la ve) se quedaba con «Tu equipo
 * menos el rival»: qué se compara, pero no qué salió.
 */
export interface LeadSummary {
  /** Cómo acabó: por delante, por detrás o igualado (dentro del margen). */
  end: "ahead" | "behind" | "even";
  final: number;
  best: { value: number; minute: number };
  worst: { value: number; minute: number };
  /** Minuto desde el que ya no cambió de lado. null si no cambió nunca. */
  since: number | null;
}

/**
 * `margin` es lo que se considera igualado: cruzar el cero por 50 de oro en el
 * minuto 2 no es perder la ventaja.
 */
export function leadSummary(minutes: number[], values: number[], margin: number): LeadSummary | null {
  const n = Math.min(minutes.length, values.length);
  if (n < 2) return null;
  let best = 0;
  let worst = 0;
  for (let i = 1; i < n; i++) {
    if (values[i] > values[best]) best = i;
    if (values[i] < values[worst]) worst = i;
  }
  const final = values[n - 1];
  const end = Math.abs(final) <= margin ? "even" : final > 0 ? "ahead" : "behind";

  let since: number | null = null;
  if (end !== "even") {
    const sign = Math.sign(final);
    // Hubo cambio si en algún momento el otro lado pasó del margen; el minuto
    // es el primero ya en este lado y sin volver a cruzar.
    if (values.slice(0, n).some((v) => v * sign < -margin)) {
      let i = n - 1;
      while (i > 0 && values[i - 1] * sign > 0) i--;
      since = minutes[i];
    }
  }
  return {
    end,
    final,
    best: { value: values[best], minute: minutes[best] },
    worst: { value: values[worst], minute: minutes[worst] },
    since,
  };
}
