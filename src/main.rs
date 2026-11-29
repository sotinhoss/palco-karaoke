mod audio;
mod game;
mod input;
mod import_status;
mod lyrics;
mod media;
mod mobile;
mod network;
mod store;
mod video;

#[cfg(target_os = "linux")]
use input::Learn;
use input::{Mapping, LABELS};
use slint::{ComponentHandle, SharedString, VecModel};
use std::{cell::RefCell, path::PathBuf, rc::Rc};
use store::Store;

slint::include_modules!();

#[derive(Clone, Copy)]
enum Screen {
    Calibration,
    Home,
    Mapping,
    Search,
    ArtistLetters,
    Artists,
    Queue,
    Diagnostics,
    Audio,
    Library,
    Results,
    LocalResults,
    Modes,
    Playing,
    Result,
    Network,
    WifiList,
    Password,
    Admin,
}

enum Work {
    Search(std::io::Result<Vec<media::ResultItem>>),
    Download(std::io::Result<media::Track>),
    Prepare(PathBuf, std::io::Result<()>),
    PlaybackLyrics(PathBuf, std::io::Result<()>),
    Thumbnails,
    Lyrics(std::io::Result<()>),
    Wifi(std::io::Result<String>),
    Connected(std::io::Result<String>),
}

const KEYS: [&str; 50] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Q", "W", "E", "R", "T", "Y", "U", "I", "O",
    "P", "A", "S", "D", "F", "G", "H", "J", "K", "L", "Ç", "⇧", "Z", "X", "C", "V", "B", "N", "M",
    "-", "⌫", "Á", "Ã", "É", "Ê", "Í", "Ó", "Ú", "@", "Espaço", "OK",
];
const MODES: [&str; 3] = ["Solo", "Batalha", "Dueto"];

struct App {
    mic_settings: [[i32; 2]; 2],
    mic_settings_path: PathBuf,
    trail: Vec<(Screen, usize)>,
    lyrics_job: Option<media::Job>,
    shift: bool,
    physical_typing: bool,
    store: Store,
    screen: Screen,
    selected: usize,
    mapping: Option<[u16; 8]>,
    learning: Mapping,
    status: String,
    import_status: String,
    notice: String,
    physical: bool,
    admin_pin: Option<String>,
    mobile_state: std::sync::Arc<std::sync::Mutex<mobile::State>>,
    library: Vec<media::Track>,
    queue: Vec<String>,
    cache_dir: PathBuf,
    search_text: String,
    results: Vec<media::ResultItem>,
    local_matches: Vec<usize>,
    online: bool,
    sounds: bool,
    last_ui_sound: Option<std::time::Instant>,
    job: Option<media::Job>,
    jobs_tx: std::sync::mpsc::Sender<(std::sync::Arc<std::sync::atomic::AtomicBool>, Work)>,
    video: Option<video::Video>,
    current: Option<media::Track>,
    lyrics: lyrics::Lyrics,
    melody: Vec<(f64, f32)>,
    note_bars: Vec<game::NoteBar>,
    mode: usize,
    paused: bool,
    audio_mode: usize,
    original_aid: i32,
    startup_instrumental: bool,
    scores: [game::Score; 2],
    original_score: u32,
    mics: [Option<game::Mic>; 2],
    score_window: i64,
    score_sample: i64,
    pitch_time: Option<f64>,
    note_hits: Vec<game::HitSegment>,
    pitch_center: f32,
    voice_lane: [f32; 2],
    voice_tail: [f32; 2],
    voice_opacity: [f32; 2],
    last_voiced: [f64; 2],
    phrases: [game::PhraseScore; 2],
    feedback_at: [f64; 2],
    displayed_feedback: [&'static str; 2],
    finish: String,
    result_at: std::time::Instant,
    result_points: u32,
    result_record: Option<u32>,
    wifi_list: Vec<String>,
    ssid: String,
    qr: Option<slint::Image>,
    mobile_url: String,
    lyric_offset: f64,
    preparing: Option<(PathBuf, media::Job)>,
    preparation_queue: std::collections::VecDeque<PathBuf>,
}

impl App {
    fn show(&self, ui: &Cabinet) {
        if !self.mobile_url.is_empty() {
            let mut state = self.mobile_state.lock().expect("estado do gabinete");
            state.library = self
                .library
                .iter()
                .map(|track| track.title.clone())
                .collect();
            state.queue = self
                .queue
                .iter()
                .map(|entry| {
                    std::path::Path::new(entry)
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            state.current = if matches!(self.screen, Screen::Playing) {
                self.current.as_ref().map(|track| track.title.clone())
            } else {
                None
            };
        }
        let keys = if matches!(self.screen, Screen::Password | Screen::Admin) {
            "•".repeat(self.search_text.chars().count())
        } else {
            self.search_text.clone()
        };
        let (title, description, entries): (&str, String, Vec<String>) = match self.screen {
            Screen::Calibration => (
                "Calibração dos microfones",
                "Fale ou cante em cada microfone e confira o nível antes de continuar.".into(),
                vec![],
            ),
            Screen::Home => (
                "",
                String::new(),
                [
                    "Biblioteca",
                    "Buscar músicas",
                    "Fila musical",
                    "Configuração",
                ]
                .map(String::from)
                .to_vec(),
            ),
            Screen::Mapping => (
                "Configure os botões",
                format!(
                    "Botão {} de 8: pressione {}.",
                    self.learning.len() + 1,
                    LABELS[self.learning.len()]
                ),
                vec![],
            ),
            Screen::Admin => (
                "PIN de manutenção",
                keys,
                (0..10)
                    .map(|i| i.to_string())
                    .chain(["Apagar".into(), "Confirmar".into()])
                    .collect(),
            ),
            Screen::Search | Screen::Password => (
                if matches!(self.screen, Screen::Search) {
                    "Pesquisa"
                } else {
                    "Senha do Wi-Fi"
                },
                keys,
                KEYS.iter()
                    .map(|key| {
                        if self.shift && matches!(self.screen, Screen::Password) {
                            key.to_lowercase()
                        } else {
                            key.to_string()
                        }
                    })
                    .collect(),
            ),
            Screen::Results => (
                "",
                "Confirme para baixar. Use apenas vídeos que você tem autorização para baixar."
                    .into(),
                self.results
                    .iter()
                    .map(|r| {
                        format!(
                            "{} · {} · {}:{:02}",
                            r.title,
                            r.channel,
                            r.duration / 60,
                            r.duration % 60
                        )
                    })
                    .collect(),
            ),
            Screen::Library => ("Biblioteca", String::new(), Vec::new()),
            Screen::ArtistLetters => ("Cantores", "Escolha a letra do nome do cantor.".into(), "ABCDEFGHIJKLMNOPQRSTUVWXYZ#⌨".chars().map(|c|c.to_string()).collect()),
            Screen::Artists => ("Cantores", self.search_text.clone(), self.artist_names()),
            Screen::LocalResults => ("Resultados da biblioteca", String::new(), Vec::new()),
            Screen::Queue => (
                "Fila musical",
                "Escolha uma música para jogar ou organize a fila.".into(),
                self.queue
                    .iter()
                    .map(|p| {
                        std::path::Path::new(p)
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into()
                    })
                    .collect(),
            ),
            Screen::Modes => (
                "Modo de jogo",
                self.current
                    .as_ref()
                    .map(|t| t.title.clone())
                    .unwrap_or_default(),
                MODES.map(String::from).into(),
            ),
            Screen::Playing => (
                self.current
                    .as_ref()
                    .map(|t| t.title.as_str())
                    .unwrap_or("Palco"),
                format!(
                    "{}  ·  {}  ·  {}",
                    MODES[self.mode],
                    ["Áudio completo", "Instrumental", "Voz isolada"][self.audio_mode],
                    if self.melody.is_empty() {
                        "Pontuação recreativa"
                    } else {
                        "Pontuação melódica"
                    }
                ),
                vec![],
            ),
            Screen::Result => (
                "Resultado",
                self.current.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
                vec!["Próxima da fila".into(), "Repetir".into(), "Voltar".into()],
            ),
            Screen::Network => (
                "Rede",
                self.mobile_url.clone(),
                vec!["Buscar redes Wi-Fi".into()],
            ),
            Screen::WifiList => (
                "Redes Wi-Fi",
                "Selecione uma rede WPA pessoal.".into(),
                self.wifi_list.clone(),
            ),
            Screen::Diagnostics => (
                "Configuração",
                format!(
                    "Mapeamento: {} · {}",
                    if self.mapping.is_some() {
                        "salvo"
                    } else {
                        "não configurado"
                    },
                    self.status
                ),
                vec![
                    "Rede e QR Code".into(),
                    "Remapear botões".into(),
                    "Buscar letra para música da biblioteca".into(),
                    format!(
                        "Modo online: {}",
                        if self.online { "ligado" } else { "desligado" }
                    ),
                    format!(
                        "Efeitos sonoros: {}",
                        if self.sounds { "ligados" } else { "desligados" }
                    ),
                    "Som".into(),
                    "Voltar".into(),
                ],
            ),
            Screen::Audio => ("Som", "Ajuste cada fonte e escolha como ouvir o karaokê.".into(), audio::rows()),
        };
        let keyboard = matches!(self.screen, Screen::Search | Screen::Password);
        let grid = matches!(
            self.screen,
            Screen::Results | Screen::Library | Screen::LocalResults
        );
        ui.set_keyboard_grid(keyboard);
        ui.set_artist_letters(matches!(self.screen, Screen::ArtistLetters));
        ui.set_search_screen(matches!(self.screen, Screen::Search));
        ui.set_catalog(grid);
        ui.set_calibrating(matches!(self.screen, Screen::Calibration));
        ui.set_audio_screen(matches!(self.screen, Screen::Audio));
        ui.set_results_screen(matches!(self.screen, Screen::Result));
        if matches!(self.screen, Screen::Result) {
            let one=self.scaled_points(self.scores[0].points);
            let two=self.scaled_points(self.scores[1].points);
            let winner=if one>two {1} else if two>one {2} else {0};
            ui.set_result_mode(self.mode as i32);
            ui.set_result_winner(winner);
            ui.set_result_title(match self.mode {
                1 if winner==1 => "Microfone 1 venceu!",
                1 if winner==2 => "Microfone 2 venceu!",
                1 => "Deu empate!", 2 => "Juntos no palco!", _ => "O palco foi seu!",
            }.into());
        }
        if matches!(self.screen, Screen::Home) {
            let summary = self.queue.first().map_or_else(
                || "Nenhuma música na fila".into(),
                |path| {
                    let next = self
                        .library
                        .iter()
                        .find(|track| track.path.as_path() == std::path::Path::new(path))
                        .map(|track| track.title.as_str())
                        .unwrap_or_else(|| {
                            std::path::Path::new(path)
                                .file_stem()
                                .and_then(|name| name.to_str())
                                .unwrap_or("Faixa local")
                        });
                    format!("{} na fila  ·  Próxima: {next}", self.queue.len())
                },
            );
            ui.set_queue_summary(summary.into());
        }
        ui.set_home(matches!(self.screen, Screen::Home));
        let start = if keyboard || matches!(self.screen, Screen::Audio | Screen::ArtistLetters) {
            0
        } else if grid {
            (self.selected / 6) * 6
        } else if matches!(self.screen, Screen::Admin) {
            (self.selected / 5) * 5
        } else {
            self.selected
                .saturating_sub(2)
                .min(entries.len().saturating_sub(5))
        };
        let limit = if matches!(self.screen, Screen::ArtistLetters) {
            28
        } else if matches!(self.screen, Screen::Audio) {
            9
        } else if keyboard {
            50
        } else if grid {
            6
        } else {
            5
        };
        let tiles = if matches!(self.screen, Screen::Results) {
            self.results
                .iter()
                .skip(start)
                .take(limit)
                .map(|r| SongTile {
                    title: r.title.clone().into(),
                    subtitle: r.channel.clone().into(),
                    word_sync: r.word_sync.is_some(),
                    line_sync: r.line_sync.is_some(),
                    duration: format!("{}:{:02}", r.duration / 60, r.duration % 60).into(),
                    thumbnail: r
                        .thumbnail
                        .as_ref()
                        .and_then(|p| slint::Image::load_from_path(p.as_ref()).ok())
                        .unwrap_or_default(),
                })
                .collect::<Vec<_>>()
        } else if grid {
            (start..start + limit)
                .filter_map(|index| self.local_index(index))
                .filter_map(|index| self.library.get(index))
                .map(|track| {
                    let lyrics = lyrics::Lyrics::load(&track.path);
                    SongTile {
                        title: display_song_title(&track.title, matches!(self.screen, Screen::LocalResults)
                            && self.trail.last().is_some_and(|(screen,_)|matches!(screen,Screen::Artists))).into(),
                        thumbnail: slint::Image::load_from_path(
                            &track.path.with_extension("thumb.jpg"),
                        )
                        .unwrap_or_default(),
                        subtitle: "".into(),
                        word_sync: lyrics.has_word_sync(),
                        line_sync: !lyrics.is_empty(),
                        ..SongTile::default()
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        ui.set_tiles(Rc::new(VecModel::from(tiles)).into());
        ui.set_entries(
            Rc::new(VecModel::from(
                entries
                    .into_iter()
                    .skip(start)
                    .take(limit)
                    .map(SharedString::from)
                    .collect::<Vec<_>>(),
            ))
            .into(),
        );
        ui.set_playing(matches!(self.screen, Screen::Playing));
        ui.set_qr(if matches!(self.screen, Screen::Network) {
            self.qr.clone().unwrap_or_default()
        } else {
            slint::Image::default()
        });
        ui.set_has_qr(matches!(self.screen, Screen::Network) && self.qr.is_some());
        ui.set_heading(title.into());
        ui.set_description(description.into());
        ui.set_song_title(
            self.current
                .as_ref()
                .map(|track| track.title.as_str())
                .unwrap_or("")
                .into(),
        );
        ui.set_song_subtitle(
            self.current
                .as_ref()
                .map(|track| track.path.file_name().unwrap_or_default().to_string_lossy())
                .as_deref()
                .unwrap_or("")
                .into(),
        );
        ui.set_selected(self.selected.saturating_sub(start) as i32);
        ui.set_visible_start(start as i32);
        let count = self.track_count();
        let page_count = if matches!(self.screen, Screen::Admin) {
            12
        } else {
            count
        };
        ui.set_has_previous(start > 0 && page_count > 0);
        ui.set_has_next(start + limit < page_count);
        ui.set_can_enqueue(
            matches!(self.screen, Screen::Library | Screen::LocalResults) && count > 0,
        );
        ui.set_status(
            if self.notice.is_empty() {
                if self.import_status.is_empty() {self.status.as_str()} else {self.import_status.as_str()}
            } else {
                self.notice.as_str()
            }
            .into(),
        );
    }

    fn local_index(&self, index: usize) -> Option<usize> {
        if matches!(self.screen, Screen::LocalResults) {
            self.local_matches.get(index).copied()
        } else {
            Some(index)
        }
    }

    fn track_count(&self) -> usize {
        match self.screen {
            Screen::Library => self.library.len(),
            Screen::LocalResults => self.local_matches.len(),
            Screen::Results => self.results.len(),
            _ => 0,
        }
    }

    fn ui_sound(&mut self, previous: Screen, selected: usize, action: usize) {
        if !self.sounds
            || matches!(previous, Screen::Playing)
            || matches!(self.screen, Screen::Playing)
        {
            return;
        }
        let changed = std::mem::discriminant(&previous) != std::mem::discriminant(&self.screen);
        if !changed && selected == self.selected && action != 4 {
            return;
        }
        if self
            .last_ui_sound
            .is_some_and(|time| time.elapsed().as_millis() < 75)
        {
            return;
        }
        let sound = if changed || selected / 6 != self.selected / 6 {
            "Tink"
        } else if action == 4 {
            "Pop"
        } else {
            "Morse"
        };
        self.last_ui_sound = Some(std::time::Instant::now());
        media::ui_sound(sound);
    }

    fn go(&mut self, screen: Screen) {
        self.physical_typing = false;
        if std::mem::discriminant(&self.screen) != std::mem::discriminant(&screen) {
            self.trail.push((self.screen, self.selected));
        }
        self.screen = screen;
        self.selected = 0;
        self.notice.clear();
    }

    fn back(&mut self) {
        if matches!(self.screen, Screen::Password | Screen::Admin) { self.search_text.clear(); }
        let (screen, selected)=self.trail.pop().unwrap_or((Screen::Home,0));
        self.screen=screen; self.selected=selected;
        self.physical_typing=false; self.notice.clear();
    }

    fn action(&mut self, action: usize, repeat: bool) {
        if action <= 3 {
            self.physical_typing = false;
        }
        if repeat && action > 3 {
            return;
        }
        if matches!(self.screen, Screen::Calibration) {
            if action <= 1 {
                self.selected = (self.selected + if action == 0 { 3 } else { 1 }) % 4;
            } else if action <= 3 {
                let mic = self.selected / 2;
                let field = self.selected % 2;
                let delta = if action == 2 { -1 } else { 1 };
                let value = &mut self.mic_settings[mic][field];
                *value = if field == 0 {
                    (*value + 2 * delta).clamp(-12, 24)
                } else {
                    (*value + delta).clamp(1, 10)
                };
                if let Some(input) = &self.mics[mic] {
                    input.configure(self.mic_settings[mic][0], self.mic_settings[mic][1]);
                }
                let saved = (|| -> std::io::Result<()> {
                    let mut file =
                        tempfile::NamedTempFile::new_in(self.mic_settings_path.parent().unwrap())?;
                    serde_json::to_writer(&mut file, &self.mic_settings)?;
                    file.persist(&self.mic_settings_path)?;
                    Ok(())
                })();
                if let Err(error) = saved {
                    self.notice = format!("Falha ao salvar ajustes: {error}");
                }
            } else if matches!(action, 4 | 5) && !repeat {
                self.screen = Screen::Home;
                self.selected = 0;
                self.trail.clear();
            }
            return;
        }
        if matches!(self.screen, Screen::Audio) {
            match action {
                0 => self.selected=self.selected.saturating_sub(1),
                1 => self.selected=(self.selected+1).min(8),
                2|3 if self.selected<8 => {
                    if let Err(error)=audio::change(self.selected,if action==2 {-1} else {1}) {self.notice=error.to_string();}
                    else {self.notice.clear();}
                    if self.sounds { media::ui_sound("Pop"); }
                }
                4 if self.selected==8 => self.back(),
                4 => media::ui_sound("Pop"),
                5 => self.back(), _=>{}
            }
            return;
        }
        if matches!(self.screen, Screen::Mapping) {
            if action == 5 {
                if self.learning.len() > 0 {
                    self.learning.back();
                } else if self.mapping.is_some() {
                    self.go(Screen::Diagnostics);
                }
            }
            return;
        }
        if matches!(self.screen, Screen::Playing) {
            match action {
                0 | 1 => {
                    if let Some(v) = &self.video {
                        let value = (v.number("volume") + if action == 0 { 5.0 } else { -5.0 })
                            .clamp(0.0, 100.0);
                        v.command(&["set", "volume", &value.to_string()]);
                    }
                }
                2 | 3 if !repeat => self.align_lyrics(action == 3),
                4 => {
                    if let Some(v) = &self.video {
                        self.paused = !self.paused;
                        v.command(&["set", "pause", if self.paused { "yes" } else { "no" }]);
                    }
                }
                5 => self.finish(),
                7 => self.cycle_audio(),
                _ => {}
            }
            return;
        }
        if action == 5 {
            self.job=None;
            self.back();
            return;
        }
        if matches!(
            self.screen,
            Screen::Search | Screen::Password | Screen::Admin
        ) {
            let admin = matches!(self.screen, Screen::Admin);
            let count = if admin { 12 } else { KEYS.len() };
            let columns = if admin { 1 } else { 10 };
            match action {
                0 => self.selected = self.selected.saturating_sub(columns),
                1 => self.selected = (self.selected + columns).min(count - 1),
                2 if columns > 1 && self.selected % columns > 0 => self.selected -= 1,
                3 if columns > 1 && self.selected % columns < columns - 1 => self.selected += 1,
                4 => {
                    let key = if admin {
                        ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "⌫", "OK"][self.selected]
                    } else {
                        KEYS[self.selected]
                    };
                    match key {
                        "⇧" => self.shift = !self.shift,
                        "⌫" => {
                            self.search_text.pop();
                        }
                        "OK" => self.submit_text(),
                        "Espaço" => self.search_text.push(' '),
                        key if self.search_text.chars().count() < 120 => {
                            let password = matches!(self.screen, Screen::Password);
                            if self.shift == password {
                                self.search_text.push_str(key);
                            } else {
                                self.search_text.push_str(&key.to_lowercase());
                            }
                        }
                        _ => {}
                    }
                }
                6 => {
                    self.search_text.pop();
                }
                7 => self.submit_text(),
                _ => {}
            }
            return;
        }
        if action == 6 && matches!(self.screen, Screen::Queue) {
            let mut queue = self.queue.clone();
            if self.selected < queue.len() {
                queue.remove(self.selected);
                self.save_queue(queue);
            }
            self.selected = self.selected.min(self.queue.len().saturating_sub(1));
            return;
        }
        if action == 6 {
            self.search_text.clear();
            self.go(Screen::ArtistLetters);
            return;
        }
        if action == 7 && matches!(self.screen, Screen::Library | Screen::LocalResults) {
            if let Some(index) = self.local_index(self.selected) {
                self.enqueue(index);
            }
            return;
        }
        if action == 7 {
            self.go(Screen::Queue);
            return;
        }
        if matches!(self.screen, Screen::Queue) && matches!(action, 2 | 3) && self.queue.len() > 1 {
            let next = if action == 2 {
                self.selected.saturating_sub(1)
            } else {
                (self.selected + 1).min(self.queue.len() - 1)
            };
            let mut queue = self.queue.clone();
            queue.swap(self.selected, next);
            if self.save_queue(queue) {
                self.selected = next;
            }
            return;
        }
        if matches!(self.screen, Screen::ArtistLetters) {
            match action {
                0=>self.selected=(self.selected+21)%28,
                1=>self.selected=(self.selected+7)%28,
                2=>self.selected=(self.selected+27)%28,
                3=>self.selected=(self.selected+1)%28,
                4=>self.confirm(), _=>{}
            }
            return;
        }
        if matches!(self.screen, Screen::Home) {
            match (self.selected, action) {
                (0, 3) => self.selected = 1,
                (1, 2) => self.selected = 0,
                (0 | 1, 1) | (3, 0) => self.selected = 2,
                (2, 0) => self.selected = 0,
                (2, 1) => self.selected = 3,
                (_, 4) => self.confirm(),
                _ => {}
            }
            return;
        }
        if matches!(self.screen, Screen::Result) && matches!(action,2|3) {
            self.selected=if action==2 {self.selected.saturating_sub(1)} else {(self.selected+1).min(2)};
            return;
        }
        let count = match self.screen {
            Screen::Home => 4,
            Screen::Diagnostics => 7,
            Screen::Library => self.library.len(),
            Screen::Queue => self.queue.len(),
            Screen::Results => self.results.len(),
            Screen::LocalResults => self.local_matches.len(),
            Screen::ArtistLetters => 28,
            Screen::Artists => self.artist_names().len(),
            Screen::Modes => 3,
            Screen::Result => 3,
            Screen::Network => 1,
            Screen::WifiList => self.wifi_list.len(),
            _ => 0,
        };
        if count == 0 {
            return;
        }
        if matches!(
            self.screen,
            Screen::Results | Screen::Library | Screen::LocalResults
        ) {
            self.selected = self.selected.min(count - 1);
            match action {
                0 if self.selected >= 3 => self.selected -= 3,
                1 if self.selected + 3 < count => self.selected += 3,
                2 if self.selected % 3 > 0 => self.selected -= 1,
                3 if self.selected % 3 < 2 && self.selected + 1 < count => self.selected += 1,
                4 => self.confirm(),
                _ => {}
            }
            return;
        }
        match action {
            0 | 2 => self.selected = (self.selected + count - 1) % count,
            1 | 3 => self.selected = (self.selected + 1) % count,
            4 => self.confirm(),
            _ => {}
        }
    }

    fn save_queue(&mut self, queue: Vec<String>) -> bool {
        match self.store.save_queue(&queue) {
            Ok(()) => {
                self.queue = queue;
                true
            }
            Err(error) => {
                self.notice = format!("Falha ao gravar fila: {error}");
                false
            }
        }
    }

    fn enqueue(&mut self, index: usize) {
        if let Some(track) = self.library.get(index) {
            if self.queue.len() >= 100 {
                self.notice = "Fila cheia.".into();
                return;
            }
            let mut queue = self.queue.clone();
            queue.push(track.path.to_string_lossy().into());
            let candidate = track.path.clone();
            if self.save_queue(queue) {
                self.notice = "Música adicionada à fila.".into();
                self.prepare_track(candidate);
            }
        }
    }

    fn choose_queue(&mut self, index: usize) {
        if let Some(path) = self.queue.get(index) {
            let path = PathBuf::from(path);
            if !path.is_file() {
                self.notice = "Arquivo da fila indisponível.".into();
                return;
            }
            let track = self
                .library
                .iter()
                .find(|t| t.path == path)
                .cloned()
                .unwrap_or_else(|| media::Track {
                    title: path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                    path,
                });
            self.current = Some(track);
            self.go(Screen::Modes);
            self.prepare_current();
        }
    }

    fn launch(
        &mut self,
        status: &str,
        work: impl FnOnce(&std::sync::atomic::AtomicBool) -> Work + Send + 'static,
    ) {
        if self.job.is_some() {
            self.notice = "Operação em andamento. Volte para cancelar.".into();
            return;
        }
        let job = media::Job::new();
        let token = job.token();
        let tx = self.jobs_tx.clone();
        self.job = Some(job);
        self.notice = status.into();
        std::thread::spawn(move || {
            let result = work(&token);
            let _ = tx.send((token, result));
        });
    }

    fn prepare_current(&mut self) {
        if let Some(track) = &self.current {
            self.prepare_track(track.path.clone());
        }
    }

    fn prepare_track(&mut self, path: PathBuf) {
        let vocal = media::stem(&path, "vocals");
        if media::stem(&path, "instrumental").is_file()
            && vocal.with_extension("pitch-v2").is_file()
        {
            return;
        }
        if !self
            .preparing
            .as_ref()
            .is_some_and(|(active, _)| *active == path)
            && !self.preparation_queue.contains(&path)
        {
            self.preparation_queue.push_back(path);
        }
        self.start_preparation();
    }

    fn start_preparation(&mut self) {
        if import_status::pending() { return; }
        if self.preparing.is_some() {
            return;
        }
        let Some(path) = self.preparation_queue.pop_front() else {
            return;
        };
        let job = media::Job::new();
        let token = job.token();
        let tx = self.jobs_tx.clone();
        self.preparing = Some((path.clone(), job));
        self.notice = "Preparando instrumental e referência vocal…".into();
        std::thread::spawn(move || {
            let result = media::prepare(&path, &token).and_then(|()| {
                let vocal = media::stem(&path, "vocals");
                if !vocal.with_extension("pitch-v2").is_file() {
                    game::reference(&vocal, &token)?;
                }
                Ok(())
            });
            let _ = tx.send((token, Work::Prepare(path, result)));
        });
    }

    fn submit_text(&mut self) {
        if self.search_text.trim().is_empty() {
            return;
        }
        let value = self.search_text.clone();
        if matches!(self.screen, Screen::Admin) {
            self.search_text.clear();
            if self.admin_pin.as_deref() == Some(value.as_str()) {
                self.go(Screen::Diagnostics);
            } else {
                self.notice = "PIN inválido.".into();
            }
        } else if matches!(self.screen, Screen::Password) {
            let ssid = self.ssid.clone();
            self.search_text.clear();
            self.launch("Conectando…", move |cancel| {
                Work::Connected(network::connect(&ssid, &value, cancel))
            });
        } else {
            let query = media::search_key(&value);
            self.local_matches = if query.is_empty() {
                Vec::new()
            } else {
                self.library
                    .iter()
                    .enumerate()
                    .filter_map(|(index, track)| {
                        let title = media::search_key(&track.title);
                        query
                            .split_whitespace()
                            .all(|word| title.contains(word))
                            .then_some(index)
                    })
                    .collect()
            };
            if !self.local_matches.is_empty() || !self.online {
                self.go(Screen::LocalResults);
                if self.local_matches.is_empty() {
                    self.notice = "Nenhuma música encontrada na biblioteca.".into();
                }
            } else {
                self.launch("Pesquisando no YouTube…", move |cancel| {
                    Work::Search(media::search(&value, cancel))
                });
            }
        }
    }

    fn artist_names(&self) -> Vec<String> { artists_for_letter(&self.library,&self.search_text) }

    fn confirm(&mut self) {
        match self.screen {
            Screen::ArtistLetters if self.selected==27 => self.go(Screen::Search),
            Screen::ArtistLetters => {
                self.search_text="ABCDEFGHIJKLMNOPQRSTUVWXYZ#".chars().nth(self.selected).unwrap_or('#').to_string();
                self.go(Screen::Artists);
            }
            Screen::Artists => {
                if let Some(artist)=self.artist_names().get(self.selected) {
                    self.local_matches=self.library.iter().enumerate().filter(|(_,track)|track.title.split_once(" - ").map(|(a,_)|a.trim()).unwrap_or("Sem cantor identificado")==artist).map(|(i,_)|i).collect();
                    self.go(Screen::LocalResults);
                }
            }
            Screen::Home => {
                if self.selected == 3 && self.admin_pin.is_some() {
                    self.search_text.clear();
                    self.go(Screen::Admin);
                } else {
                    self.go([
                        Screen::Library,
                        Screen::ArtistLetters,
                        Screen::Queue,
                        Screen::Diagnostics,
                    ][self.selected]);
                }
            }
            Screen::Library | Screen::LocalResults => {
                self.current = self
                    .local_index(self.selected)
                    .and_then(|index| self.library.get(index))
                    .cloned();
                if self.current.is_none() {
                    return;
                }
                self.go(Screen::Modes);
                self.prepare_current();
            }
            Screen::Queue => self.choose_queue(self.selected),
            Screen::Modes => {
                self.mode = self.selected;
                self.play();
            }
            Screen::Results => {
                if !self.online {
                    return;
                }
                let Some(item) = self.results.get(self.selected).cloned() else {
                    return;
                };
                let dir = self.cache_dir.clone();
                self.launch("Baixando vídeo…", move |cancel| {
                    Work::Download(media::download(&item, &dir, cancel).map(|track| {
                        let _ = media::thumbnail(&track.path, cancel);
                        let saved = item.word_sync.is_some_and(|id| {
                            lyrics::save_match(&track.path, id, true, cancel).is_ok()
                        });
                        if !saved
                            && !item.line_sync.is_some_and(|id| {
                                lyrics::save_match(&track.path, id, false, cancel).is_ok()
                            })
                        {
                            let _ = lyrics::ensure(&track, cancel);
                        }
                        track
                    }))
                });
            }
            Screen::Diagnostics => match self.selected {
                0 => self.go(Screen::Network),
                1 if self.physical => self.go(Screen::Mapping),
                1 => self.notice = "Inicie com --input para cadastrar o encoder.".into(),
                2 if !self.online => self.notice = "Ative o modo online para buscar letras.".into(),
                2 => {
                    let Some(track) = self.current.clone() else {
                        self.notice =
                            "Escolha uma música na biblioteca antes de usar esta ação.".into();
                        return;
                    };
                    if let Some((artist, title)) = track
                        .title
                        .split_once(" - ")
                        .map(|(a, t)| (a.to_owned(), t.to_owned()))
                    {
                        self.launch("Buscando letra compatível…", move |cancel| {
                            let duration = media::duration(&track.path, cancel);
                            Work::Lyrics(duration.and_then(|d| {
                                lyrics::fetch(&track.path, &title, &artist, d, cancel)
                            }))
                        });
                    } else {
                        self.notice =
                            "Nomeie o arquivo como Artista - Música para procurar a letra.".into();
                    }
                }
                3 => match self.store.set_preference("online", !self.online) {
                    Ok(()) => {
                        self.online = !self.online;
                        if !self.online {
                            self.job = None;
                            self.lyrics_job = None;
                        }
                    }
                    Err(error) => self.notice = format!("Falha ao salvar configuração: {error}"),
                },
                4 => match self.store.set_preference("sounds", !self.sounds) {
                    Ok(()) => self.sounds = !self.sounds,
                    Err(error) => self.notice = format!("Falha ao salvar configuração: {error}"),
                },
                5 => self.go(Screen::Audio),
                _ => self.back(),
            },
            Screen::Network => self.launch("Procurando redes…", move |cancel| {
                Work::Wifi(network::wifi(cancel))
            }),
            Screen::WifiList => {
                self.ssid = self.wifi_list[self.selected].clone();
                self.search_text.clear();
                self.go(Screen::Password);
            }
            Screen::Result => match self.selected {
                0 if !self.queue.is_empty() => self.choose_queue(0),
                1 => self.play(),
                _ => self.go(Screen::Home),
            },
            _ => {}
        }
    }

    fn align_lyrics(&mut self, forward: bool) {
        let (Some(video), Some(track)) = (&self.video, &self.current) else {
            return;
        };
        let time = video.number("time-pos");
        if !time.is_finite() || time < 0.0 {
            return;
        }
        let Some(start) = self
            .lyrics
            .adjacent_phrase_start(time + self.lyric_offset, forward)
        else {
            return;
        };
        let offset = start - time;
        let target = track.path.with_extension("offset");
        let saved = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut file = tempfile::NamedTempFile::new_in(
                target.parent().unwrap_or(std::path::Path::new(".")),
            )?;
            write!(file, "{offset}")?;
            file.persist(target)?;
            Ok(())
        })();
        if let Err(error) = saved {
            eprintln!("Falha ao salvar ajuste da letra: {error}");
        }
        self.lyric_offset = offset;
        self.score_window = self.lyrics.active_phrase(start).unwrap_or(-1);
        self.phrases = [game::PhraseScore::default(); 2];
        self.feedback_at = [-10.0; 2];
    }

    fn cycle_audio(&mut self) {
        let (Some(video), Some(track)) = (&self.video, &self.current) else {
            return;
        };
        if self.original_aid <= 0 {
            return;
        }
        for step in 1..=3 {
            let mode = (self.audio_mode + step) % 3;
            let changed = if mode == 0 {
                video.command(&["set", "aid", &self.original_aid.to_string()])
            } else {
                let path = media::stem(
                    &track.path,
                    if mode == 1 { "instrumental" } else { "vocals" },
                );
                if !path.is_file() {
                    continue;
                }
                video.command(&["audio-add", &path.to_string_lossy(), "select"])
            };
            if changed {
                self.audio_mode = mode;
            }
            break;
        }
    }

    fn play(&mut self) {
        let Some(track) = self.current.as_ref() else {
            return;
        };
        let Some(v) = self.video.as_ref() else {
            self.notice = "libmpv indisponível nesta sessão.".into();
            return;
        };
        if self.mode != 0 && self.mics.iter().any(Option::is_none) {
            self.notice = "Configure dois microfones para este modo.".into();
            return;
        }
        self.lyrics = lyrics::Lyrics::load(&track.path);
        self.melody = game::melody(&media::stem(&track.path, "vocals").with_extension("pitch"));
        self.note_bars = game::note_bars(&self.melody);
        self.lyric_offset = std::fs::read_to_string(track.path.with_extension("offset"))
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0);
        self.original_score = game::original_score(&self.melody, |time| {
            if self.lyrics.is_empty() {
                Some((time / 3.0) as i64)
            } else {
                self.lyrics.active_phrase(time + self.lyric_offset)
            }
        });
        self.audio_mode = 0;
        self.original_aid = 0;
        self.startup_instrumental = media::stem(&track.path, "instrumental").is_file();
        v.end();
        let path = track.path.to_string_lossy().into_owned();
        v.command(&["set", "mute", "no"]);
        v.command(&["set", "volume", &audio::settings().music.to_string()]);
        v.command(&["af", "set", audio::music_filter()]);
        v.command(&[
            "set",
            "pause",
            if self.startup_instrumental {
                "yes"
            } else {
                "no"
            },
        ]);
        v.command(&["set", "aid", "auto"]);
        v.command(&["loadfile", &path, "replace"]);
        self.paused = false;
        self.score_window = -1;
        self.score_sample = -1;
        self.pitch_time = None;
        self.note_hits.clear();
        self.voice_opacity = [0.0; 2];
        self.last_voiced = [f64::NEG_INFINITY; 2];
        self.phrases = [game::PhraseScore::default(); 2];
        self.feedback_at = [-10.0; 2];
        self.displayed_feedback = [""; 2];
        self.scores = [game::Score::default(); 2];
        self.go(Screen::Playing);
        self.lyrics_job = None;
        if self.online && !self.lyrics.has_word_sync() {
            if let Some(track) = self.current.clone() {
                let job = media::Job::new();
                let token = job.token();
                let tx = self.jobs_tx.clone();
                self.lyrics_job = Some(job);
                self.notice = "Buscando letra sincronizada…".into();
                std::thread::spawn(move || {
                    let result = lyrics::ensure(&track, &token);
                    let _ = tx.send((token, Work::PlaybackLyrics(track.path, result)));
                });
            }
        }
    }

    fn scaled_points(&self, points: u32) -> u32 {
        (f64::from(points) * game::difficulty_multiplier(self.original_score)).round() as u32
    }

    fn finish(&mut self) {
        for (score, phrase) in self.scores.iter_mut().zip(&mut self.phrases) {
            if let Some(accuracy) = phrase.finish() {
                score.evaluate(accuracy);
            }
        }
        self.lyrics_job = None;
        if let Some(v) = &self.video {
            v.command(&["stop"]);
        }
        let scores = self.scores.map(|score| self.scaled_points(score.points));
        self.finish = match self.mode {
            1 => format!(
                "Jogador 1: {} · Jogador 2: {} · {}",
                scores[0],
                scores[1],
                match scores[0].cmp(&scores[1]) {
                    std::cmp::Ordering::Greater => "Jogador 1 venceu",
                    std::cmp::Ordering::Less => "Jogador 2 venceu",
                    std::cmp::Ordering::Equal => "Empate",
                }
            ),
            2 => format!(
                "Jogador 1: {} · Jogador 2: {} · Dueto: {}",
                scores[0],
                scores[1],
                scores[0] + scores[1]
            ),
            _ => String::new(),
        };
        if self.sounds { media::ui_sound("Victory"); }
        self.result_at = std::time::Instant::now();
        self.result_record = None;
        self.result_points = match self.mode {
            1 => scores[0].max(scores[1]),
            2 => scores[0] + scores[1],
            _ => scores[0],
        };
        if let Some(track) = &self.current {
            let path = track.path.to_string_lossy().into_owned();
            let record_key = if self.original_score > 0 {
                format!("normalized-v1:{path}")
            } else {
                path.clone()
            };
            self.result_record = self
                .store
                .record(&record_key, self.mode, self.result_points)
                .ok();
            if let Some(index) = self.queue.iter().position(|entry| entry == &path) {
                let mut queue = self.queue.clone();
                queue.remove(index);
                self.save_queue(queue);
            }
        }
        if let Some((screen, selected)) = self.trail.pop() {
            self.screen = screen;
            self.selected = selected;
        }
        self.go(Screen::Result);
    }

    fn tick(&mut self, ui: &Cabinet) {
        if !matches!(self.screen, Screen::Playing) {
            return;
        }
        let Some(v) = self.video.as_mut() else { return };
        let end = v.end();
        if end != 0 {
            if end < 0 {
                self.go(Screen::Home);
                self.notice = "Falha ao reproduzir mídia.".into();
            } else {
                self.finish();
            }
            self.show(ui);
            return;
        }
        if let Some(frame) = v.frame() {
            ui.set_video_frame(frame);
        }
        let time = v.number("time-pos");
        if time < 0.0 {
            return;
        }
        let lyric_time = time + self.lyric_offset;
        let window = if self.lyrics.is_empty() {
            (time / 3.0) as i64
        } else {
            self.lyrics.active_phrase(lyric_time).unwrap_or(-1)
        };
        if !self.paused {
            let players = if self.mode == 0 { 1 } else { 2 };
            if window != self.score_window {
                self.score_window = window;
                for player in 0..players {
                    if let Some(accuracy) = self.phrases[player].finish() {
                        self.scores[player].evaluate(accuracy);
                        self.displayed_feedback[player] = self.scores[player].feedback;
                        self.feedback_at[player] = time;
                    }
                }
            }
            let sample = (time / 0.064) as i64;
            if window >= 0 && sample != self.score_sample {
                self.score_sample = sample;
                let targets = game::nearby_notes(&self.melody, time);
                for player in 0..players {
                    if let Some(mic) = self.mics[player].as_ref().filter(|mic| mic.active()) {
                        self.phrases[player].sample(mic.pitch(), targets, !self.melody.is_empty());
                    }
                }
            }
        }
        if self.original_aid == 0 {
            self.original_aid = (v.number("aid") as i32).max(0);
        }
        if self.startup_instrumental && self.original_aid > 0 {
            self.startup_instrumental = false;
            if let Some(track) = &self.current {
                let stem = media::stem(&track.path, "instrumental");
                if v.command(&["audio-add", &stem.to_string_lossy(), "select"]) {
                    self.audio_mode = 1;
                }
            }
            v.command(&["set", "pause", "no"]);
        }
        ui.set_audio_label(["Completo", "Instrumental", "Voz isolada"][self.audio_mode].into());
        let (done, rest, next) = self.lyrics.at(lyric_time);
        ui.set_lyric_entrance(self.lyrics.entrance(lyric_time));
        ui.set_has_lyrics(!self.lyrics.is_empty());
        let pause=self.lyrics.pause_progress(lyric_time);
        ui.set_lyric_wait(pause.is_some());
        ui.set_lyric_pause_progress(pause.unwrap_or(0.0));
        ui.set_done(done.into());
        ui.set_rest(rest.into());
        ui.set_next_line(next.into());
        let start = time - 1.5;
        let end = time + 4.5;
        let bars = game::visible_bars(&self.note_bars, start, end);
        let target = game::target_at(&self.melody, time);
        let anchor = target
            .map(game::semitone)
            .or_else(|| bars.first().map(|bar| bar.note))
            .unwrap_or(69.0);
        let center = if bars.is_empty() {
            anchor
        } else {
            let low = bars.iter().map(|bar| bar.note).fold(anchor, f32::min);
            let high = bars.iter().map(|bar| bar.note).fold(anchor, f32::max);
            (low + high) / 2.0
        };
        let previous_time = self.pitch_time.replace(time);
        let dt = previous_time.map_or(0.016, |previous| (time - previous).clamp(0.0, 0.05)) as f32;
        let smoothing = |seconds: f32| 1.0 - (-dt / seconds).exp();
        if previous_time.is_none() {
            self.pitch_center = center;
        } else if !bars.is_empty() {
            self.pitch_center += (center - self.pitch_center) * smoothing(0.28);
        }
        let center = self.pitch_center;
        let position = |note: f32| (0.5 - (note - center) / 28.0).clamp(0.08, 0.92);
        let players = if self.mode == 0 { 1 } else { 2 };
        let pitches = std::array::from_fn::<_, 2, _>(|i| {
            self.mics[i]
                .as_ref()
                .filter(|mic| mic.active())
                .map_or(0.0, game::Mic::pitch)
        });
        self.note_hits.retain(|hit|hit.end>=start && hit.start<=end);
        if !self.paused {
            if let Some(previous)=previous_time.filter(|p|time>=*p && time-*p<=0.25) {
                for bar in bars {
                    let hz=440.0*2f32.powf((bar.note-69.0)/12.0);
                    for (player,pitch) in pitches[..players].iter().enumerate() {
                        if game::matches_pitch(*pitch,hz) {game::record_hit(&mut self.note_hits,bar,player,previous,time);}
                    }
                }
            }
        }
        let bars=bars.iter().map(|bar|PitchBar{
            full_span:((bar.end-bar.start)/6.0) as f32,
            left:((bar.start.max(start)-start)/6.0) as f32,
            span:((bar.end.min(end)-bar.start.max(start))/6.0).max(0.0) as f32,
            lane:position(bar.note),
        }).collect::<Vec<_>>();
        let hits=self.note_hits.iter().filter(|h|h.end>start && h.start<end).map(|hit|PitchHit{
            left:((hit.start.max(start)-start)/6.0) as f32,
            span:((hit.end.min(end)-hit.start.max(start))/6.0).max(0.0) as f32,
            lane:position(hit.note),second:hit.player==1,
        }).collect::<Vec<_>>();
        ui.set_pitch_hits(Rc::new(VecModel::from(hits)).into());
        let markers = pitches[..players]
            .iter()
            .enumerate()
            .map(|(i, &pitch)| {
                let voiced = pitch.is_finite() && pitch > 0.0;
                if voiced {
                    self.last_voiced[i] = time;
                    let note = game::semitone(pitch);
                    let folded = note - ((note - anchor) / 12.0).round() * 12.0;
                    let lane = position(folded);
                    if self.voice_opacity[i] < 0.02 {
                        self.voice_lane[i] = lane;
                        self.voice_tail[i] = lane;
                    }
                    self.voice_lane[i] += (lane - self.voice_lane[i]) * smoothing(0.11);
                }
                self.voice_tail[i] += (self.voice_lane[i] - self.voice_tail[i]) * smoothing(0.17);
                let visible = time - self.last_voiced[i] <= 0.22;
                let alpha = if visible { 1.0 } else { 0.0 };
                self.voice_opacity[i] +=
                    (alpha - self.voice_opacity[i]) * smoothing(if voiced { 0.075 } else { 0.14 });
                PitchMarker {
                    lane: self.voice_lane[i],
                    tail: self.voice_tail[i],
                    alpha: self.voice_opacity[i],
                    second: i == 1,
                }
            })
            .collect::<Vec<_>>();
        ui.set_has_pitch(!self.melody.is_empty());
        ui.set_pitch_bars(Rc::new(VecModel::from(bars)).into());
        ui.set_pitch_markers(Rc::new(VecModel::from(markers)).into());
        let duration = v.number("duration");
        ui.set_multiplayer(self.mode != 0);
        ui.set_score(format!("{}", self.scaled_points(self.scores[0].points)).into());
        ui.set_score_two(format!("{}", self.scaled_points(self.scores[1].points)).into());
        ui.set_feedback(self.displayed_feedback[0].into());
        ui.set_feedback_two(self.displayed_feedback[1].into());
        ui.set_burst(((time - self.feedback_at[0]) / 0.85).clamp(0.0, 1.0) as f32);
        ui.set_burst_two(((time - self.feedback_at[1]) / 0.85).clamp(0.0, 1.0) as f32);
        ui.set_progress(if duration > 0.0 {
            (time / duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        });
        let seconds = time as u64;
        ui.set_elapsed(format!("{:02}:{:02}", seconds / 60, seconds % 60).into());
    }

    fn completed(&mut self, work: Work) {
        match work {
            Work::PlaybackLyrics(path, result) => {
                self.lyrics_job = None;
                if matches!(self.screen, Screen::Playing)
                    && self
                        .current
                        .as_ref()
                        .is_some_and(|track| track.path == path)
                {
                    self.lyrics = lyrics::Lyrics::load(&path);
                    self.notice = if result.is_ok() {
                        String::new()
                    } else {
                        "Letra sincronizada indisponível".into()
                    };
                }
                return;
            }
            Work::Prepare(path, result) => {
                self.preparing = None;
                if matches!(self.screen, Screen::Playing)
                    && self
                        .current
                        .as_ref()
                        .is_some_and(|track| track.path == path)
                    && result.is_ok()
                {
                    self.melody =
                        game::melody(&media::stem(&path, "vocals").with_extension("pitch"));
                    self.note_bars = game::note_bars(&self.melody);
                    self.note_hits.clear();
                    self.phrases = [game::PhraseScore::default(); 2];
                }
                self.start_preparation();
                if self.preparing.is_none() {
                    self.notice = match result {
                        Ok(()) => "Karaokê pronto.".into(),
                        Err(error) => format!("Falha ao preparar instrumental: {error}"),
                    };
                }
                return;
            }
            Work::Thumbnails => return,
            _ => {}
        }
        self.job = None;
        let message = match work {
            Work::PlaybackLyrics(..) | Work::Prepare(..) | Work::Thumbnails => unreachable!(),
            Work::Search(Ok(items)) => {
                self.results = items;
                self.go(Screen::Results);
                if self.results.is_empty() {
                    "Nenhum vídeo encontrado.".into()
                } else {
                    String::new()
                }
            }
            Work::Download(Ok(track)) => {
                let path = track.path.clone();
                if !self.library.iter().any(|entry| entry.path == track.path) {
                    self.library.push(track);
                }
                self.go(Screen::Library);
                self.prepare_track(path);
                if self.preparing.is_some() {
                    "Vídeo disponível · preparando instrumental…".into()
                } else {
                    "Vídeo disponível na biblioteca.".into()
                }
            }
            Work::Lyrics(Ok(())) => "Letra sincronizada salva.".into(),
            Work::Wifi(Ok(lines)) => {
                self.wifi_list = network::names(&lines);
                self.go(Screen::WifiList);
                if self.wifi_list.is_empty() {
                    "Nenhuma rede disponível.".into()
                } else {
                    String::new()
                }
            }
            Work::Connected(Ok(_)) => {
                self.go(Screen::Network);
                "Wi-Fi conectado.".into()
            }
            Work::Search(Err(e))
            | Work::Download(Err(e))
            | Work::Lyrics(Err(e))
            | Work::Wifi(Err(e))
            | Work::Connected(Err(e)) => format!("Falha: {e}"),
        };
        self.notice = message;
    }

    #[cfg(target_os = "linux")]
    fn physical_button(&mut self, code: u16, repeat: bool) {
        if matches!(self.screen, Screen::Mapping) {
            if repeat {
                return;
            }
            match self.learning.learn(code) {
                Learn::Next => self.notice.clear(),
                Learn::Duplicate => {
                    self.notice = "Este botão já foi usado. Pressione outro.".into()
                }
                Learn::Complete(codes) => match self.store.save(codes) {
                    Ok(()) => {
                        self.mapping = Some(codes);
                        self.screen = Screen::Calibration;
                        self.selected = 0;
                        self.trail.clear();
                        self.notice = "Mapeamento salvo.".into();
                    }
                    Err(error) => {
                        self.notice =
                            format!("Não foi possível salvar. Repita o mapeamento: {error}")
                    }
                },
            }
        } else if let Some(step) = input::volume_step(code) {
            input::adjust_system_volume(step);
        } else if let Some(action) = self.mapping.and_then(|m| m.iter().position(|v| *v == code)) {
            let (screen, selected) = (self.screen, self.selected);
            self.action(action, repeat);
            self.ui_sound(screen, selected, action);
        }
    }
}

fn display_song_title(title:&str, song_only:bool)->String {
    let title=title.trim();
    let clean=title.rsplit_once(" [").filter(|(_,tail)| {
        let Some(id)=tail.strip_suffix(']') else {return false;};
        id.len()==11 && id.bytes().all(|b|b.is_ascii_alphanumeric() || b==b'-' || b==b'_')
    }).map_or(title,|(name,_)|name);
    if song_only {clean.split_once(" - ").map(|(_,song)|song.trim()).unwrap_or(clean).into()} else {clean.into()}
}

fn artists_for_letter(tracks:&[media::Track],letter:&str)->Vec<String> {
    let mut names=std::collections::BTreeSet::new();
    for track in tracks {
        let artist=track.title.split_once(" - ").map(|(a,_)|a.trim()).unwrap_or("Sem cantor identificado");
        let normalized=media::search_key(artist).to_uppercase();
        let first=normalized.trim().chars().next().unwrap_or('#');
        if (letter=="#" && !first.is_ascii_alphabetic()) || letter.chars().next()==Some(first) {names.insert(artist.to_owned());}
    }
    names.into_iter().collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut windowed = false;
    let mut catalog_folder = None;
    let mut device = None;
    let mut remap = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--windowed") => windowed = true,
            Some("--library") => {
                catalog_folder = Some(PathBuf::from(
                    args.next().ok_or("Informe a pasta após --library")?,
                ));
            }
            Some("--remap") => remap = true,
            Some("--input") => {
                device = Some(PathBuf::from(
                    args.next().ok_or("Informe o caminho após --input")?,
                ))
            }
            _ => {
                return Err(
                    "Uso: karaoke [--windowed] [--library PASTA] [--remap] [--input /dev/input/by-id/…]".into(),
                )
            }
        }
    }
    if device.is_some() && !cfg!(target_os = "linux") {
        return Err("--input exige Linux".into());
    }
    if remap && device.is_none() {
        return Err("--remap exige --input".into());
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .ok_or("Configure XDG_DATA_HOME ou HOME")?
        .join("palco");
    std::fs::create_dir_all(&data)?;
    let store = Store::open(&data.join("cabinet.sqlite3"))?;
    let mapping = store.mapping()?;
    let online = store.preference("online")?;
    let sounds = store.preference("sounds")?;
    let queue = store.queue()?;
    let media_dir = data.join("musicas");
    let cache_dir = data.join("cache");
    std::fs::create_dir_all(&media_dir)?;
    std::fs::create_dir_all(&cache_dir)?;
    #[cfg(target_os = "macos")]
    if catalog_folder.is_none() {
        catalog_folder = media::choose_catalog_folder()?;
        if catalog_folder.is_none() {
            return Ok(());
        }
    }
    let mut library = if let Some(folder) = catalog_folder {
        let library = media::catalog_library(&folder).map_err(|error| {
            format!(
                "Não foi possível abrir {}: {error}",
                folder.join("catalog.json").display()
            )
        })?;
        if library.is_empty() {
            return Err("Nenhum MP4 do catálogo foi encontrado na pasta selecionada.".into());
        }
        library
    } else {
        media::library(&media_dir)
    };
    let protected: Vec<_> = queue.iter().map(PathBuf::from).collect();
    let budget = std::env::var("PALCO_CACHE_BYTES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20 * 1024 * 1024 * 1024);
    if let Err(error) = media::prune(&cache_dir, &protected, budget) {
        eprintln!("Limpeza do cache: {error}");
    }
    library.extend(media::library(&cache_dir));
    let (jobs_tx, jobs_rx) = std::sync::mpsc::channel();
    let (mobile_tx, mobile_rx) = std::sync::mpsc::sync_channel(16);
    let mobile_state = std::sync::Arc::new(std::sync::Mutex::new(mobile::State::default()));
    let admin_pin = std::env::var("PALCO_ADMIN_PIN").ok();
    if admin_pin.as_ref().is_some_and(|pin| {
        !(4..=12).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit())
    }) {
        return Err("PALCO_ADMIN_PIN precisa ter de 4 a 12 dígitos".into());
    }
    let mut qr = None;
    let mut mobile_url = String::new();
    if let Ok(address) = std::env::var("PALCO_MOBILE_BIND") {
        let pin = std::env::var("PALCO_MOBILE_PIN")?;
        if !(4..=12).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
            return Err("PALCO_MOBILE_PIN precisa ter de 4 a 12 dígitos".into());
        }
        let address: std::net::SocketAddr = address.parse()?;
        mobile_url = format!("http://{address}/");
        mobile::start(address, pin, mobile_tx, mobile_state.clone())?;
        qr = qr_image(&mobile_url);
    }
    audio::init(data.join("audio.json"));
    let mics = [1, 2].map(|i| {
        std::env::var(format!("PALCO_MIC_{i}"))
            .ok()
            .or_else(|| (cfg!(target_os = "macos") && i == 1).then(|| "default".into()))
            .map(game::Mic::start)
    });
    let mic_settings_path = data.join("microfones.json");
    let mut mic_settings: [[i32; 2]; 2] = std::fs::read(&mic_settings_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or([[0, 5]; 2]);
    for (mic, settings) in mics.iter().zip(&mut mic_settings) {
        settings[0] = settings[0].clamp(-12, 24);
        settings[1] = settings[1].clamp(1, 10);
        if let Some(mic) = mic {
            mic.configure(settings[0], settings[1]);
        }
    }
    let physical = device.is_some();
    let ui = Cabinet::new()?;
    ui.set_keyboard_enabled(!physical);
    ui.window().set_fullscreen(!windowed);
    let thumbnails = library
        .iter()
        .map(|track| track.path.clone())
        .collect::<Vec<_>>();
    let thumb_tx = jobs_tx.clone();
    std::thread::spawn(move || {
        let job = media::Job::new();
        let token = job.token();
        for path in thumbnails {
            if !path.with_extension("thumb.jpg").exists() && media::thumbnail(&path, &token).is_ok()
            {
                let _ = thumb_tx.send((
                    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    Work::Thumbnails,
                ));
            }
        }
    });
    let app = Rc::new(RefCell::new(App {
        store,
        mic_settings,
        mic_settings_path,
        screen: if physical && (remap || mapping.is_none()) {
            Screen::Mapping
        } else {
            Screen::Calibration
        },
        selected: 0,
        trail: Vec::new(),
        lyrics_job: None,
        shift: false,
        physical_typing: false,
        mapping,
        learning: Mapping::default(),
        physical,
        admin_pin,
        mobile_state,
        notice: String::new(),
        queue,
        library,
        cache_dir,
        results: Vec::new(),
        local_matches: Vec::new(),
        online,
        sounds,
        last_ui_sound: None,
        search_text: String::new(),
        job: None,
        jobs_tx,
        video: video::Video::new(),
        current: None,
        lyrics: lyrics::Lyrics::default(),
        melody: Vec::new(),
        note_bars: Vec::new(),
        mode: 0,
        paused: false,
        audio_mode: 0,
        original_aid: 0,
        startup_instrumental: false,
        scores: [game::Score::default(); 2],
        original_score: 0,
        mics,
        score_window: -1,
        score_sample: -1,
        pitch_time: None,
        note_hits: Default::default(),
        pitch_center: 69.0,
        voice_lane: [0.5; 2],
        voice_tail: [0.5; 2],
        voice_opacity: [0.0; 2],
        last_voiced: [f64::NEG_INFINITY; 2],
        phrases: [game::PhraseScore::default(); 2],
        feedback_at: [-10.0; 2],
        displayed_feedback: [""; 2],
        finish: String::new(),
        result_at: std::time::Instant::now(),
        result_points: 0,
        result_record: None,
        wifi_list: Vec::new(),
        ssid: String::new(),
        qr,
        mobile_url,
        lyric_offset: 0.0,
        preparing: None,
        preparation_queue: std::collections::VecDeque::new(),
        import_status: String::new(),
        status: if physical {
            "Conectando controle físico…"
        } else {
            ""
        }
        .into(),
    }));
    ui.set_physical_controls(!input::keyboard_connected());
    let keyboard_timer = slint::Timer::default();
    let keyboard_ui = ui.as_weak();
    keyboard_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(500),
        move || {
            if let Some(ui) = keyboard_ui.upgrade() {
                ui.set_physical_controls(!input::keyboard_connected());
            }
        },
    );
    app.borrow().show(&ui);
    let weak = ui.as_weak();
    let state = Rc::clone(&app);
    ui.on_action(move |action, repeat| {
        if let Some(ui) = weak.upgrade() {
            let mut app = state.borrow_mut();
            let (screen, selected) = (app.screen, app.selected);
            app.action(action as usize, repeat);
            app.ui_sound(screen, selected, action as usize);
            app.show(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = Rc::clone(&app);
    ui.on_pick(move |index| {
        if let Some(ui) = weak.upgrade() {
            let mut app = state.borrow_mut();
            let (screen, selected) = (app.screen, app.selected);
            app.selected = index as usize;
            app.action(4, false);
            app.ui_sound(screen, selected, 4);
            app.show(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = Rc::clone(&app);
    ui.on_page(move |next| {
        if let Some(ui) = weak.upgrade() {
            let mut app = state.borrow_mut();
            let (screen, selected) = (app.screen, app.selected);
            let (size, count) = if matches!(screen, Screen::Admin) {
                (5, 12)
            } else {
                (6, app.track_count())
            };
            let start = selected / size * size;
            let target = if next {
                start + size
            } else {
                start.saturating_sub(size)
            };
            if target < count {
                app.selected = target;
                app.ui_sound(screen, selected, 0);
                app.show(&ui);
            }
        }
    });
    let weak = ui.as_weak();
    let state = Rc::clone(&app);
    ui.on_search_key(move |text, kind| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let mut app = state.borrow_mut();
        if !matches!(app.screen, Screen::Search) {
            return;
        }
        match kind {
            1 => {
                app.search_text.pop();
                app.physical_typing = true;
            }
            2 if app.physical_typing => app.submit_text(),
            2 => app.action(4, false),
            _ => {
                let remaining = 120usize.saturating_sub(app.search_text.chars().count());
                let printable: String = text
                    .chars()
                    .filter(|c| !c.is_control() && !(0xe000..=0xf8ff).contains(&(*c as u32)))
                    .take(remaining)
                    .collect();
                if !printable.is_empty() {
                    app.search_text.push_str(&printable);
                    app.physical_typing = true;
                }
            }
        }
        app.show(&ui);
    });
    #[cfg(target_os = "linux")]
    let input_rx = device.map(|path| {
        let (tx, rx) = std::sync::mpsc::sync_channel(64);
        input::listen(path, move |event| {
            let _ = tx.try_send(event);
        });
        rx
    });
    let import_rx=import_status::watch(media_dir.clone());
    let weak = ui.as_weak();
    let badge_clock=std::time::Instant::now();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(16),
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            ui.set_badge_rotation((badge_clock.elapsed().as_secs_f32()*90.0)%360.0);
            let mut app = app.borrow_mut();
            for update in import_rx.iter().flat_map(|rx|rx.try_iter()) {
                match update {
                    import_status::Update::Progress(message)=>app.import_status=message,
                    import_status::Update::Complete(tracks)=>{
                        let mut known:std::collections::HashSet<_>=app.library.iter().map(|t|t.path.clone()).collect();
                        let count=tracks.len();
                        app.library.extend(tracks.into_iter().filter(|t|known.insert(t.path.clone())));
                        app.import_status=format!("Importação concluída · {count} músicas disponíveis nos internos");
                    }
                }
                if app.notice.is_empty() {ui.set_status(app.import_status.clone().into());}
            }
            #[cfg(target_os = "linux")]
            for event in input_rx.iter().flat_map(|rx| rx.try_iter()).take(64) {
                match event {
                    input::Event::Status(s) => app.status = s.into(),
                    input::Event::Button(code, repeat) => app.physical_button(code, repeat),
                }
                app.show(&ui);
            }
            for (token, job) in jobs_rx.try_iter() {
                if token.load(std::sync::atomic::Ordering::Relaxed) {
                    continue;
                }
                app.completed(job);
                app.show(&ui);
            }
            for index in mobile_rx.try_iter().take(16) {
                app.enqueue(index);
                app.show(&ui);
            }
            if matches!(app.screen, Screen::Calibration) {
                let meters = app
                    .mics
                    .iter()
                    .enumerate()
                    .map(|(i, mic)| {
                        let (level, status) = match mic {
                            None => (0.0, "Não configurado"),
                            Some(mic) if !mic.active() => (0.0, "Aguardando sinal"),
                            Some(mic) => {
                                let rms = mic.level();
                                let db = 20.0 * rms.max(0.0001).log10();
                                let gate = game::Mic::threshold(app.mic_settings[i][1]);
                                (
                                    ((db + 70.0) / 48.0).clamp(0.0, 1.0),
                                    if rms >= 1.0 {
                                        "Sinal muito alto"
                                    } else if mic.pitch() > 0.0 {
                                        "Nota detectada"
                                    } else if rms >= gate {
                                        "Sinal presente · sustente uma nota"
                                    } else {
                                        "Sinal abaixo do limiar"
                                    },
                                )
                            }
                        };
                        MicMeter {
                            label: if let Some(mic) = mic {
                                format!("Microfone {} ({}) · {status}", i + 1, mic.device()).into()
                            } else {
                                format!("Microfone {} · {status}", i + 1).into()
                            },
                            level,
                            gain: format!("Ganho  {:+} dB", app.mic_settings[i][0]).into(),
                            sensitivity: format!("Sensibilidade  {}/10", app.mic_settings[i][1])
                                .into(),
                        }
                    })
                    .collect::<Vec<_>>();
                ui.set_mic_meters(Rc::new(VecModel::from(meters)).into());
            }
            if matches!(app.screen, Screen::Result) {
                let time = app.result_at.elapsed().as_secs_f32();
                let p=(time/1.1).clamp(0.0,1.0);
                let ease=1.0-(1.0-p).powi(3);
                ui.set_result_one_points(format!("{}",(app.scaled_points(app.scores[0].points) as f32*ease).round() as u32).into());
                ui.set_result_two_points(format!("{}",(app.scaled_points(app.scores[1].points) as f32*ease).round() as u32).into());
                ui.set_result_entrance(ease);
                let original =
                    (app.original_score > 0).then_some(if app.mode == 2 { 20_000 } else { 10_000 });
                let cards = [
                    ("Cantor original", original),
                    ("Esta partida", Some(app.result_points)),
                    ("Recorde", app.result_record),
                ];
                for (i, (_, value)) in cards.iter().enumerate() {
                    let t = ((time - i as f32 * 0.14) / 0.8).clamp(0.0, 1.0);
                    let progress = 1.0 - (1.0 - t).powi(3);
                    let number = value.map_or_else(
                        || "—".into(),
                        |value| format!("{:05}", (value as f32 * progress).round() as u32),
                    );
                    match i {
                        0 => {
                            ui.set_original_points(number.into());
                            ui.set_original_reveal(progress);
                        }
                        1 => {
                            ui.set_player_points(number.into());
                            ui.set_player_reveal(progress);
                        }
                        _ => {
                            ui.set_record_points(number.into());
                            ui.set_record_reveal(progress);
                        }
                    }
                }
            }
            app.tick(&ui);
        },
    );
    ui.run()?;
    Ok(())
}

fn qr_image(url: &str) -> Option<slint::Image> {
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    let width = code.width();
    let side = width + 8;
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(side as u32, side as u32);
    for (index, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (index % side, index / side);
        let dark = x >= 4
            && y >= 4
            && x < width + 4
            && y < width + 4
            && code[(x - 4, y - 4)] == qrcode::Color::Dark;
        let v = if dark { 0 } else { 255 };
        *pixel = slint::Rgb8Pixel { r: v, g: v, b: v };
    }
    Some(slint::Image::from_rgb8(buffer))
}

#[cfg(test)]
mod artist_navigation_tests {
    use super::*;
    #[test] fn groups_singers_by_initial_and_handles_accents_and_numbers() {
        let tracks:Vec<_>=["Ágata - Canção", "Ágata - Outra", "Ana - Sol", "14 Bis - Lua", "Banda - Céu"].iter().map(|title|media::Track{title:(*title).into(),path:PathBuf::new()}).collect();
        let artists=artists_for_letter(&tracks,"A");
        assert_eq!(artists.len(),2);assert!(artists.contains(&"Ágata".into()));assert!(artists.contains(&"Ana".into()));
        assert_eq!(artists_for_letter(&tracks,"#"),vec!["14 Bis"]);
        assert!(artists_for_letter(&tracks,"Z").is_empty());
    }
}

#[cfg(test)]
mod song_title_tests {
    use super::display_song_title;
    #[test] fn hides_video_ids_and_artist_only_in_artist_results() {
        assert_eq!(display_song_title("Cantor - Música [gntxCgDMVw8]",true),"Música");
        assert_eq!(display_song_title("Cantor - Música [gntxCgDMVw8]",false),"Cantor - Música");
        assert_eq!(display_song_title("Cantor - Música [Ao vivo]",true),"Música [Ao vivo]");
        assert_eq!(display_song_title("Música sem artista",true),"Música sem artista");
    }
}
