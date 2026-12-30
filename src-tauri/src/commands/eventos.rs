use super::*;

/// Nombre canónico (en inglés, el de Riot) del tipo de dragón que da la API.
///
/// Devolvía los nombres en español y se incrustaban en frases inglesas: salía
/// "Your team took the de Montaña Dragon". La traducción es cosa del frontend
/// (`describeEvent` / i18n), que es quien sabe en qué idioma está la interfaz;
/// aquí solo se normaliza el código de la API a su nombre.
fn translate_dragon(dtype: &str) -> &'static str {
    match dtype.to_lowercase().as_str() {
        "fire" => "Infernal",
        "earth" | "mountain" => "Mountain",
        "water" | "ocean" => "Ocean",
        "air" | "cloud" => "Cloud",
        "hextech" => "Hextech",
        "chemtech" => "Chemtech",
        "elder" => "Elder",
        _ => "Elemental",
    }
}

/// Determina a qué equipo pertenece una estructura (torre/inhibidor) por su nombre.
/// "Turret_T1_..."/"Barracks_T1_..." = ORDER (azul); "..._T2_..." = CHAOS (rojo).
fn structure_owner_team(name: &str) -> Option<&'static str> {
    if name.contains("_T1_") {
        Some("ORDER")
    } else if name.contains("_T2_") {
        Some("CHAOS")
    } else {
        None
    }
}

/// Clasifica un nombre como aliado (Some(true)) o enemigo (Some(false)) respecto al
/// equipo del jugador; None si no se conoce el equipo de ese nombre.
fn classify_ally(
    name: &str,
    player_team: &str,
    team_map: &HashMap<String, String>,
) -> Option<bool> {
    team_map.get(&strip_tag(name)).map(|t| t == player_team)
}

/// Convierte un evento de la API de Riot en un MatchEvent enriquecido y centrado en el
/// jugador. Devuelve None para eventos que no nos interesan (kills ajenos, spawns, etc.).
pub(super) fn map_lol_event(
    ev: &LolEvent,
    active_name: &str,
    player_team: &str,
    team_map: &HashMap<String, String>,
    game_time_offset: f64,
) -> Option<MatchEvent> {
    let an = strip_tag(active_name);
    let stolen = ev
        .stolen
        .as_deref()
        .map_or(false, |s| s.eq_ignore_ascii_case("true"));
    let stolen_txt = if stolen { " (stolen)" } else { "" };

    // Datos estructurados del suceso. Los rellena cada rama que tenga algo que
    // decir; el frontend compone la frase a partir de ellos y solo cae a
    // `description` cuando vienen vacíos (partidas grabadas antes de esto).
    let mut actor: Option<String> = None;
    let mut target: Option<String> = None;
    let mut detail: Option<String> = None;

    // (tipo, subtype, descripción)
    let (ty, subtype, description): (&str, Option<&str>, String) = match ev.event_name.as_str() {
        "GameStart" => ("GameStart", None, "Game start".to_string()),
        "GameEnd" => {
            let res = ev.result.as_deref().unwrap_or("");
            if res.eq_ignore_ascii_case("win") {
                ("GameEnd", Some("win"), "Victory".to_string())
            } else if res.eq_ignore_ascii_case("lose") {
                ("GameEnd", Some("lose"), "Defeat".to_string())
            } else {
                ("GameEnd", None, "Game over".to_string())
            }
        }
        "FirstBlood" => {
            let recip = ev.recipient.as_deref().unwrap_or("");
            if strip_tag(recip) == an {
                (
                    "FirstBlood",
                    Some("kill"),
                    "First blood".to_string(),
                )
            } else {
                return None; // primera sangre ajena: no nos interesa
            }
        }
        "ChampionKill" => {
            let killer = ev.killer_name.as_deref().unwrap_or("");
            let victim = ev.victim_name.as_deref().unwrap_or("Enemigo");
            if strip_tag(killer) == an {
                actor = Some(an.to_string());
                target = Some(strip_tag(victim).to_string());
                (
                    "ChampionKill",
                    Some("kill"),
                    format!("Killed {}", strip_tag(victim)),
                )
            } else if strip_tag(victim) == an {
                actor = Some(strip_tag(killer).to_string());
                target = Some(an.to_string());
                (
                    "ChampionKill",
                    Some("death"),
                    format!("Killed by {}", strip_tag(killer)),
                )
            } else if ev
                .assisters
                .as_ref()
                .map_or(false, |a| a.iter().any(|n| strip_tag(n) == an))
            {
                actor = Some(strip_tag(killer).to_string());
                target = Some(strip_tag(victim).to_string());
                (
                    "ChampionKill",
                    Some("assist"),
                    format!("Assisted killing {}", strip_tag(victim)),
                )
            } else {
                return None; // kill que no te involucra
            }
        }
        "Multikill" => {
            let killer = ev.killer_name.as_deref().unwrap_or("");
            if strip_tag(killer) != an {
                return None;
            }
            let streak = ev.kill_streak.unwrap_or(0);
            let desc = match streak {
                2 => "Double kill",
                3 => "Triple kill",
                4 => "Quadra kill",
                5 => "Pentakill",
                _ => "Multi kill",
            };
            actor = Some(an.to_string());
            detail = Some(streak.to_string());
            ("Multikill", Some("kill"), desc.to_string())
        }
        "TurretKilled" => {
            let killer = ev.killer_name.as_deref().unwrap_or("");
            let is_killer = strip_tag(killer) == an;
            let is_assister = ev.assisters.as_ref().map_or(false, |a| a.iter().any(|n| strip_tag(n) == an));
            
            if !is_killer && !is_assister {
                return None;
            }

            let turret = ev.turret_killed.as_deref().unwrap_or("");
            match structure_owner_team(turret) {
                Some(owner) if owner == player_team => (
                    "TowerKill",
                    Some("ally"),
                    "Lost an allied tower".to_string(),
                ),
                Some(_) => (
                    "TowerKill",
                    Some("enemy"),
                    "Destroyed an enemy tower".to_string(),
                ),
                // Riot cambió los nombres y ya no traen `_T1_`/`_T2_` (en agosto de
                // 2026 llegaban todas así). Si la tiraste tú, era del rival.
                None => (
                    "TowerKill",
                    Some("enemy"),
                    "Destroyed an enemy tower".to_string(),
                ),
            }
        }
        "InhibKilled" => {
            let killer = ev.killer_name.as_deref().unwrap_or("");
            let is_killer = strip_tag(killer) == an;
            let is_assister = ev.assisters.as_ref().map_or(false, |a| a.iter().any(|n| strip_tag(n) == an));
            
            if !is_killer && !is_assister {
                return None;
            }

            let inhib = ev.inhib_killed.as_deref().unwrap_or("");
            match structure_owner_team(inhib) {
                Some(owner) if owner == player_team => (
                    "InhibKill",
                    Some("ally"),
                    "Lost an allied inhibitor".to_string(),
                ),
                Some(_) => (
                    "InhibKill",
                    Some("enemy"),
                    "Destroyed an enemy inhibitor".to_string(),
                ),
                None => (
                    "InhibKill",
                    Some("enemy"),
                    "Destroyed an enemy inhibitor".to_string(),
                ),
            }
        }
        "DragonKill" => {
            let dtype = translate_dragon(ev.dragon_type.as_deref().unwrap_or(""));
            let ally = classify_ally(
                ev.killer_name.as_deref().unwrap_or(""),
                player_team,
                team_map,
            );
            let sub = ally.map(|a| if a { "ally" } else { "enemy" });
            detail = Some(dtype.to_string());
            let desc = match ally {
                Some(true) => format!("Your team took the {} Dragon{}", dtype, stolen_txt),
                Some(false) => format!("Enemy took the {} Dragon{}", dtype, stolen_txt),
                None => format!("{} Dragon{}", dtype, stolen_txt),
            };
            ("DragonKill", sub, desc)
        }
        "HeraldKill" => {
            let ally = classify_ally(
                ev.killer_name.as_deref().unwrap_or(""),
                player_team,
                team_map,
            );
            let sub = ally.map(|a| if a { "ally" } else { "enemy" });
            let desc = match ally {
                Some(true) => format!("Your team took Rift Herald{}", stolen_txt),
                Some(false) => format!("Enemy took Rift Herald{}", stolen_txt),
                None => format!("Rift Herald{}", stolen_txt),
            };
            ("HeraldKill", sub, desc)
        }
        "BaronKill" => {
            let ally = classify_ally(
                ev.killer_name.as_deref().unwrap_or(""),
                player_team,
                team_map,
            );
            let sub = ally.map(|a| if a { "ally" } else { "enemy" });
            let desc = match ally {
                Some(true) => format!("Your team killed Baron Nashor{}", stolen_txt),
                Some(false) => format!("Enemy killed Baron Nashor{}", stolen_txt),
                None => format!("Baron Nashor{}", stolen_txt),
            };
            ("BaronKill", sub, desc)
        }
        _ => return None, // MinionsSpawning, FirstBrick, Ace, Inhib respawn, etc.
    };

    Some(MatchEvent {
        r#type: ty.to_string(),
        subtype: subtype.map(|s| s.to_string()),
        time: (ev.event_time - game_time_offset).max(0.0),
        description,
        actor,
        target,
        // "stolen" es un matiz que ya venia en la frase; se saca aparte para que
        // el frontend pueda pintarlo como quiera.
        detail: if stolen_txt.is_empty() { detail } else { Some(match detail {
            Some(d) => format!("{},stolen", d),
            None => "stolen".to_string(),
        }) },
    })
}
