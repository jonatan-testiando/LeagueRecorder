//! Quién eres tú entre los diez de una partida de Riot.
//!
//! `MatchMetadata.champion` es el nombre VISIBLE que da la API del juego en el
//! idioma del cliente («Maestro Yi», «K'Sante», «마스터 이»), y el de Match-V5 es
//! el id («MasterYi», «KSante»). Compararlos tal cual sólo acierta con los
//! campeones que se escriben igual en los dos: con el resto, la partida se
//! quedaba sin analizar. Nadie más debe comparar nombres: se pregunta aquí.

use crate::riot_api::ParticipantDto;
use crate::storage::MatchMetadata;

/// Tu índice en `participants` de Match-V5 (el `participantId` es uno más).
///
/// 1. El `is_self` que guardó la sincronización, que sale de tu puuid. El
///    marcador guardado va en el mismo orden que los participantes.
/// 2. Sin él (partidas sincronizadas antes de guardar el marcador, o con uno
///    rehecho comparando nombres), el KDA, el oro y el daño: la sincronización
///    los copió del participante con tu puuid.
/// 3. Como último recurso, el nombre. Con el mismo campeón en los dos equipos
///    no se adivina.
pub fn indice(meta: &MatchMetadata, participants: &[ParticipantDto]) -> Option<usize> {
    if meta.participants.len() == participants.len() {
        if let Some(i) = meta.participants.iter().position(|p| p.is_self) {
            return Some(i);
        }
    }
    unico(participants, |p| mismas_cifras(meta, p)).or_else(|| {
        let clave = crate::jungle_records::clave_campeon(&meta.champion);
        unico(participants, |p| {
            p.championName == meta.champion
                || (!clave.is_empty() && crate::jungle_records::clave_campeon(&p.championName) == clave)
        })
    })
}

/// Tu `participantId` (1-10), que es como te llama la timeline.
pub fn participant_id(meta: &MatchMetadata, participants: &[ParticipantDto]) -> Option<i32> {
    indice(meta, participants).map(|i| i as i32 + 1)
}

fn mismas_cifras(meta: &MatchMetadata, p: &ParticipantDto) -> bool {
    meta.gold_earned == Some(p.goldEarned)
        && meta.damage_dealt == Some(p.totalDamageDealtToChampions)
        && meta.kda.as_deref() == Some(format!("{}/{}/{}", p.kills, p.deaths, p.assists).as_str())
}

fn unico(participants: &[ParticipantDto], es: impl Fn(&ParticipantDto) -> bool) -> Option<usize> {
    let mut i = participants.iter().enumerate().filter(|(_, p)| es(p)).map(|(i, _)| i);
    let primero = i.next()?;
    i.next().is_none().then_some(primero)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Participant;

    const CAMPEONES: [&str; 10] = [
        "Gwen", "MasterYi", "Ahri", "Jinx", "Thresh", "KSante", "Viego", "TwistedFate", "MissFortune", "Nunu",
    ];

    /// Diez jugadores con cifras distintas entre sí.
    fn dto() -> Vec<ParticipantDto> {
        CAMPEONES
            .iter()
            .enumerate()
            .map(|(i, c)| {
                serde_json::from_value(serde_json::json!({
                    "puuid": format!("p{i}"), "kills": i, "deaths": 2, "assists": 3,
                    "goldEarned": 10_000 + i, "totalDamageDealtToChampions": 20_000 + i,
                    "win": i < 5, "championName": c, "teamId": if i < 5 { 100 } else { 200 },
                }))
                .unwrap()
            })
            .collect()
    }

    fn partida(visible: &str) -> MatchMetadata {
        MatchMetadata { champion: visible.into(), ..Default::default() }
    }

    /// Como la deja la sincronización: el marcador con tu `is_self`.
    fn sincronizada(visible: &str, yo: usize) -> MatchMetadata {
        MatchMetadata {
            participants: (0..10)
                .map(|i| Participant { champion: CAMPEONES[i].into(), is_self: i == yo, ..Default::default() })
                .collect(),
            ..partida(visible)
        }
    }

    /// El marcador sin `is_self`, con las cifras que copió la sincronización.
    fn sin_is_self(visible: &str, yo: usize) -> MatchMetadata {
        let p = &dto()[yo];
        MatchMetadata {
            kda: Some(format!("{}/{}/{}", p.kills, p.deaths, p.assists)),
            gold_earned: Some(p.goldEarned),
            damage_dealt: Some(p.totalDamageDealtToChampions),
            ..sincronizada(visible, 99)
        }
    }

    #[test]
    fn el_nombre_visible_no_hace_falta() {
        let ps = dto();
        for (visible, yo) in [("Maestro Yi", 1), ("K'Sante", 5), ("마스터 이", 1), ("卡牌大师", 7), ("Unknown", 3)] {
            assert_eq!(indice(&sincronizada(visible, yo), &ps), Some(yo), "{visible} con is_self");
            assert_eq!(indice(&sin_is_self(visible, yo), &ps), Some(yo), "{visible} por sus cifras");
            // Sincronizada antes de que se guardara el marcador.
            let vieja = MatchMetadata { participants: Vec::new(), ..sin_is_self(visible, yo) };
            assert_eq!(participant_id(&vieja, &ps), Some(yo as i32 + 1), "{visible} sin marcador");
        }
    }

    #[test]
    fn el_nombre_es_el_ultimo_recurso() {
        let mut ps = dto();
        for (visible, yo) in [("Gwen", 0), ("K'Sante", 5), ("Miss Fortune", 8), ("Nunu & Willump", 9)] {
            assert_eq!(indice(&partida(visible), &ps), Some(yo), "{visible}");
        }
        // Un nombre no latino no deja ninguna letra que comparar: no casa con nadie.
        assert_eq!(indice(&partida("마스터 이"), &ps), None);
        ps[4].championName = String::new();
        assert_eq!(indice(&partida("마스터 이"), &ps), None);
        // El mismo campeón en los dos equipos: sin más datos, no se adivina.
        ps[6].championName = "Gwen".into();
        assert_eq!(indice(&partida("Gwen"), &ps), None);
        assert_eq!(indice(&sincronizada("Gwen", 6), &ps), Some(6));
    }
}
