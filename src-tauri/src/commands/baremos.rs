use super::*;

// ---------------------------------------------------------------------------
// Baremos de población
// ---------------------------------------------------------------------------

/// Un número del DTO crudo de Riot, venga como entero o como decimal.
fn num(v: Option<&serde_json::Value>) -> Option<f64> {
    v?.as_f64()
}

/// Arma los pares (clave del baremo, valor) de una partida.
///
/// `info` es el bloque `info` del `riot_match.json` cacheado, o `None` si esa
/// partida no lo tiene: sin él se pierden `turret_damage_per_min`,
/// `control_wards` y `solo_kills` (viven sólo en el DTO crudo) y el resto se
/// sirve igual. `compare_all` acepta una lista más corta sin quejarse.
///
/// Devuelve también el puesto, que es la otra mitad de la coordenada del
/// baremo. Separado del comando para poder probarlo con un participante de
/// mentira, que es donde de verdad se equivoca uno: en el mapeo.
fn metricas_de_partida(
    m: &MatchMetadata,
    info: Option<&serde_json::Value>,
) -> Result<(String, Vec<(&'static str, f64)>), String> {
    let idx = m
        .participants
        .iter()
        .position(|p| p.is_self)
        .ok_or_else(|| "This match has not been synced with Riot yet".to_string())?;
    let yo = &m.participants[idx];

    // El denominador de todas las tasas: la duración de la partida SEGÚN RIOT,
    // que es la que usa Riot en sus `challenges` y con la que se midió el
    // baremo. `metadata.game_duration` es la del VÍDEO, que lleva la pantalla
    // de carga pegada delante y estiraría el denominador un minuto largo.
    // (Riot da segundos desde el parche 11.20 y milisegundos en las anteriores,
    // sin renombrar el campo.)
    let dur_s = num(info.and_then(|i| i.get("gameDuration")))
        .map(|d| if d > 20_000.0 { d / 1000.0 } else { d })
        .filter(|d| *d > 0.0)
        .unwrap_or(m.game_duration);
    if !(dur_s > 0.0) {
        return Err("This match has no duration, so per-minute rates cannot be computed".to_string());
    }
    let dur = dur_s / 60.0;

    let dto = info
        .and_then(|i| i.get("participants"))
        .and_then(|p| p.get(idx));
    // `to_participant` construye `metadata.participants` recorriendo el DTO en
    // orden, así que el índice de `is_self` vale para los dos.
    let challenges = dto.and_then(|d| d.get("challenges"));

    let dano_equipo: i64 = m
        .participants
        .iter()
        .filter(|p| p.team_id == yo.team_id)
        .map(|p| p.damage as i64)
        .sum();
    let kills_equipo: i64 = m
        .participants
        .iter()
        .filter(|p| p.team_id == yo.team_id)
        .map(|p| p.kills as i64)
        .sum();

    let mut v: Vec<(&'static str, f64)> = vec![
        ("cs_per_min", yo.cs as f64 / dur),
        ("deaths_per_game", yo.deaths as f64),
        // El KDA de verdad, no `MatchMetadata.kda`, que es la cadena "K/D/A".
        ("kda", (yo.kills + yo.assists) as f64 / (yo.deaths.max(1)) as f64),
        ("gold_per_min", yo.gold as f64 / dur),
        ("damage_per_min", yo.damage as f64 / dur),
        ("vision_score_per_min", yo.vision_score as f64 / dur),
        ("wards_per_min", yo.wards_placed as f64 / dur),
        ("kills_per_game", yo.kills as f64),
        ("assists_per_game", yo.assists as f64),
    ];
    if dano_equipo > 0 {
        v.push(("damage_share", yo.damage as f64 / dano_equipo as f64));
    }

    // Participación en kills: la de Riot manda. La reconstrucción cuenta lo
    // mismo pero redondea distinto, y el baremo se midió con la suya.
    let kp = num(challenges.and_then(|c| c.get("killParticipation"))).or_else(|| {
        (kills_equipo > 0).then(|| (yo.kills + yo.assists) as f64 / kills_equipo as f64)
    });
    if let Some(kp) = kp {
        v.push(("kill_participation", kp));
    }

    if let Some(g) = m.gold_diff_15 {
        v.push(("gold_diff_15", g as f64));
    }
    if let Some(x) = m.xp_diff_15 {
        v.push(("xp_diff_15", x as f64));
    }
    if let Some(c) = m.cs_diff_15 {
        v.push(("cs_diff_15", c as f64));
    }

    if let Some(d) = num(dto.and_then(|d| d.get("damageDealtToTurrets"))) {
        v.push(("turret_damage_per_min", d / dur));
    }
    if let Some(c) = num(challenges.and_then(|c| c.get("controlWardsPlaced"))) {
        v.push(("control_wards", c));
    }
    if let Some(s) = num(challenges.and_then(|c| c.get("soloKills"))) {
        v.push(("solo_kills", s));
    }

    Ok((yo.role.clone(), v))
}

/// Compara las métricas de una partida contra la población de su rango y
/// puesto: "un jungla de tu rango hace 6,2 de CS por minuto; tú hiciste 4,8".
///
/// `percentile` es SIEMPRE el percentil crudo, también donde lo bueno es tener
/// menos: en `deaths_per_game` un 90 significa "mueres más que el 90%". La
/// inversión la hace la UI mirando `lower_is_better`, para que el signo se vea
/// donde se pinta y no quede escondido dentro de una tabla.
pub fn get_match_benchmarks_bloqueante(
    match_id: String,
) -> Result<Vec<crate::benchmarks::MetricComparison>, String> {
    let _medida = crate::medida::Tramo::nuevo("bloqueante/get_match_benchmarks");
    let mut metadata = crate::storage::get_match_metadata(&match_id)?;

    // `cs_diff_15` no existía cuando se sincronizaron las partidas viejas. Se
    // repone de la timeline ya cacheada (no cuesta cuota de API) y se guarda,
    // así que sólo se paga una vez por partida.
    if metadata.cs_diff_15.is_none() {
        if let Some(nuevo) = cs_diff_15_cacheado(&metadata) {
            metadata.cs_diff_15 = Some(nuevo);
            let _ = crate::storage::modificar(&match_id, |m| m.cs_diff_15 = Some(nuevo));
        }
    }

    let info = crate::storage::load_raw_match(&match_id)
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
    let (rol, valores) = metricas_de_partida(&metadata, info.as_ref().and_then(|v| v.get("info")))?;

    // El tramo sale de `tier_bucket`, que ya viene calculado y guardado con el
    // rango que el jugador TENÍA al jugarla. `rank_tier` es el crudo y no vale:
    // habría que traducirlo, y sobre todo puede haber cambiado desde entonces.
    Ok(crate::benchmarks::compare_all(
        metadata.tier_bucket.as_deref(),
        &rol,
        &valores,
    ))
}

/// Comando de [`get_match_benchmarks_bloqueante`] fuera del hilo principal: en Tauri 2 un
/// comando síncrono corre en el hilo de la ventana y la congela mientras
/// toca disco.
#[tauri::command]
pub async fn get_match_benchmarks(match_id: String) -> Result<Vec<crate::benchmarks::MetricComparison>, String> {
    let _medida = crate::medida::Tramo::nuevo("cmd/get_match_benchmarks");
    tauri::async_runtime::spawn_blocking(move || get_match_benchmarks_bloqueante(match_id)).await.map_err(|e| e.to_string())?
}

/// `cs_diff_15` de una partida vieja, de su timeline cacheada. `None` si no la
/// tiene guardada: pedirla gastaría cuota por una sola métrica.
fn cs_diff_15_cacheado(m: &MatchMetadata) -> Option<i32> {
    let raw_tl = crate::storage::load_raw_timeline(&m.id)?;
    let raw = crate::storage::load_raw_match(&m.id)?;
    let tl = serde_json::from_str::<crate::riot_api::TimelineDto>(&raw_tl).ok()?;
    let details = serde_json::from_str::<crate::riot_api::MatchDto>(&raw).ok()?;
    let idx = m.participants.iter().position(|p| p.is_self)?;
    crate::riot_api::cs_diff_15_de(&tl, (idx as i32) + 1, &details.info.participants)
}

#[cfg(test)]
mod benchmark_tests {
    use super::*;
    use crate::storage::Participant;

    fn jugador(is_self: bool, team_id: i32) -> Participant {
        Participant {
            champion: "Lux".into(),
            name: "yo".into(),
            team_id,
            win: true,
            level: 18,
            kills: 6,
            deaths: 4,
            assists: 10,
            cs: 180,
            gold: 12_000,
            is_self,
            items: vec![],
            spells: vec![],
            tag: String::new(),
            damage: 24_000,
            vision_score: 30,
            wards_placed: 12,
            role: "MIDDLE".into(),
        }
    }

    /// Un participante recortado del `riot_match.json`: sólo los campos que el
    /// mapeo lee del DTO crudo.
    fn info_recortada() -> serde_json::Value {
        serde_json::json!({
            "gameDuration": 1800,
            "participants": [
                {
                    "damageDealtToTurrets": 3600,
                    "challenges": {
                        "killParticipation": 0.64,
                        "controlWardsPlaced": 3,
                        "soloKills": 2
                    }
                },
                { "damageDealtToTurrets": 100, "challenges": {} }
            ]
        })
    }

    fn partida() -> MatchMetadata {
        let mut otro = jugador(false, 100);
        otro.damage = 16_000;
        otro.kills = 4;
        MatchMetadata {
            id: "m".into(),
            // Distinta de la de Riot a propósito: la del vídeo lleva la
            // pantalla de carga pegada y NO debe ser el denominador.
            game_duration: 1920.0,
            participants: vec![jugador(true, 100), otro],
            gold_diff_15: Some(450),
            xp_diff_15: Some(-120),
            cs_diff_15: Some(11),
            tier_bucket: Some("medio".into()),
            ..Default::default()
        }
    }

    fn valor(v: &[(&str, f64)], k: &str) -> f64 {
        v.iter().find(|(m, _)| *m == k).unwrap_or_else(|| panic!("falta {k}")).1
    }

    #[test]
    fn mapea_el_participante_a_las_claves_del_baremo() {
        let m = partida();
        let info = info_recortada();
        let (rol, v) = metricas_de_partida(&m, Some(&info)).unwrap();
        assert_eq!(rol, "MIDDLE");

        // 30 minutos según Riot, no los 32 del vídeo.
        assert!((valor(&v, "cs_per_min") - 6.0).abs() < 1e-9);
        assert!((valor(&v, "gold_per_min") - 400.0).abs() < 1e-9);
        assert!((valor(&v, "damage_per_min") - 800.0).abs() < 1e-9);
        assert!((valor(&v, "vision_score_per_min") - 1.0).abs() < 1e-9);
        assert!((valor(&v, "wards_per_min") - 0.4).abs() < 1e-9);
        assert!((valor(&v, "turret_damage_per_min") - 120.0).abs() < 1e-9);

        assert_eq!(valor(&v, "deaths_per_game"), 4.0);
        assert_eq!(valor(&v, "kills_per_game"), 6.0);
        assert_eq!(valor(&v, "assists_per_game"), 10.0);
        // (6+10)/4, no la cadena "6/4/10" del campo `kda`.
        assert_eq!(valor(&v, "kda"), 4.0);
        // 24.000 de 40.000 del equipo.
        assert!((valor(&v, "damage_share") - 0.6).abs() < 1e-9);
        // La de Riot manda sobre la reconstrucción (que daría 16/10).
        assert!((valor(&v, "kill_participation") - 0.64).abs() < 1e-9);
        assert_eq!(valor(&v, "control_wards"), 3.0);
        assert_eq!(valor(&v, "solo_kills"), 2.0);

        assert_eq!(valor(&v, "gold_diff_15"), 450.0);
        assert_eq!(valor(&v, "xp_diff_15"), -120.0);
        assert_eq!(valor(&v, "cs_diff_15"), 11.0);
    }

    /// Sin el DTO crudo se sirve lo que se pueda y no se inventa el resto.
    #[test]
    fn sin_dto_crudo_omite_las_metricas_que_solo_estan_ahi() {
        let m = partida();
        let (_, v) = metricas_de_partida(&m, None).unwrap();
        for k in ["turret_damage_per_min", "control_wards", "solo_kills"] {
            assert!(v.iter().all(|(n, _)| *n != k), "{k} no debería estar");
        }
        // Sin `gameDuration` de Riot cae a la del vídeo, que es lo único que hay.
        assert!((valor(&v, "cs_per_min") - 180.0 / 32.0).abs() < 1e-9);
        // Y la participación se reconstruye del scoreboard: (6+10)/10.
        assert!((valor(&v, "kill_participation") - 1.6).abs() < 1e-9);
    }

    /// Sin `is_self` no hay a quién comparar, y decirlo es mejor que devolver
    /// una lista vacía que la UI pintaría como "todo a cero".
    #[test]
    fn sin_jugador_propio_es_un_error() {
        let mut m = partida();
        for p in m.participants.iter_mut() {
            p.is_self = false;
        }
        assert!(metricas_de_partida(&m, None).is_err());
    }

    /// El tramo desconocido no puede colarse como "alto": el baremo cae
    /// entonces al del puesto sobre el corpus entero.
    #[test]
    fn un_tramo_que_no_existe_cae_al_baremo_del_puesto() {
        let con_tramo = crate::benchmarks::median("cs_per_min", Some("alto"), "MIDDLE").unwrap();
        let sin_tramo = crate::benchmarks::median("cs_per_min", Some("xxx"), "MIDDLE").unwrap();
        let general = crate::benchmarks::median("cs_per_min", None, "MIDDLE").unwrap();
        assert_eq!(sin_tramo, general);
        assert_ne!(sin_tramo, con_tramo);
    }
}
