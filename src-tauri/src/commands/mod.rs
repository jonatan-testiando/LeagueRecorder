use crate::riot_live_api::{strip_tag, LolApiClient, LolEvent};
use crate::awareness::{self, AwarenessRecord, CameraPress, GameSnapshot};
use crate::recuperacion::Estado;
use crate::recorder::{
    detect_system_audio_device, is_recording, start_recording, stop_recording,
    RecorderState,
};
use crate::storage::{
    delete_match_files, load_all_matches, MatchEvent, MatchMetadata,
    MouseEventData,
};
use crate::training::{MetronomeEvent, MetronomeRunner, TrainingState};
use crate::ultimate::UltState;
use chrono::Local;
use reqwest::multipart;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, State};
use tokio::sync::Mutex;
// Utilidades para Duration y compatibilidad
use std::time::Duration;

mod partida;
mod ajustes;
mod biblioteca;
mod grabacion;
mod analisis;
mod monitor;
mod eventos;
mod clips;
mod baremos;

pub use partida::*;
pub use ajustes::*;
pub use biblioteca::*;
pub use grabacion::*;
pub use analisis::*;
pub use monitor::*;
use eventos::*;
pub use clips::*;
pub use baremos::*;
