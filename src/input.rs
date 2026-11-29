pub const LABELS: [&str; 8] = [
    "Cima",
    "Baixo",
    "Esquerda",
    "Direita",
    "Confirmar",
    "Voltar",
    "Pesquisar",
    "Fila",
];

pub enum Learn {
    Next,
    Duplicate,
    Complete([u16; 8]),
}

#[derive(Default)]
pub struct Mapping {
    pending: Vec<u16>,
}

impl Mapping {
    pub fn len(&self) -> usize {
        self.pending.len()
    }
    pub fn back(&mut self) {
        self.pending.pop();
    }
    pub fn learn(&mut self, code: u16) -> Learn {
        if self.pending.contains(&code) {
            return Learn::Duplicate;
        }
        self.pending.push(code);
        if self.pending.len() == 8 {
            return Learn::Complete(std::mem::take(&mut self.pending).try_into().unwrap());
        }
        Learn::Next
    }
}

#[cfg(target_os = "linux")]
pub fn listen(path: std::path::PathBuf, send: impl Fn(Event) + Send + 'static) {
    use evdev::{Device, EventType};
    use std::{
        collections::HashMap,
        thread,
        time::{Duration, Instant},
    };
    thread::spawn(move || loop {
        match Device::open(&path).and_then(|mut dev| {
            dev.grab()?;
            dev.set_nonblocking(true)?;
            Ok(dev)
        }) {
            Ok(mut dev) => {
                send(Event::Status("Controle físico conectado."));
                let mut held = HashMap::new();
                let mut released = HashMap::new();
                loop {
                    let now = Instant::now();
                    match dev.fetch_events() {
                        Ok(events) => {
                            for ev in events.filter(|e| e.event_type() == EventType::KEY) {
                                let code = ev.code();
                                match ev.value() {
                                    0 => {
                                        held.remove(&code);
                                        released.insert(code, now);
                                    }
                                    1 if !held.contains_key(&code)
                                        && released.get(&code).is_none_or(|t| {
                                            now.duration_since(*t).as_millis() >= 30
                                        }) =>
                                    {
                                        held.insert(code, now + Duration::from_millis(380));
                                        send(Event::Button(code, false));
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(_) => break,
                    }
                    for (&code, next) in &mut held {
                        if now >= *next {
                            *next = now + Duration::from_millis(110);
                            send(Event::Button(code, true));
                        }
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
            Err(_) => send(Event::Status(
                "Controle indisponível. Confira o cabo e as permissões.",
            )),
        }
        thread::sleep(Duration::from_secs(1));
    });
}

#[cfg(target_os = "linux")]
pub enum Event {
    Status(&'static str),
    Button(u16, bool),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_eight_distinct_inputs_and_supports_undo() {
        let mut mapping = Mapping::default();
        assert!(matches!(mapping.learn(10), Learn::Next));
        assert!(matches!(mapping.learn(10), Learn::Duplicate));
        assert_eq!(mapping.len(), 1);
        mapping.back();
        for code in 1..8 {
            assert!(matches!(mapping.learn(code), Learn::Next));
        }
        assert!(matches!(
            mapping.learn(8),
            Learn::Complete([1, 2, 3, 4, 5, 6, 7, 8])
        ));
        assert_eq!(mapping.len(), 0);
    }
}

// Os bits de teclas distinguem teclados de encoders, controles e hotkeys.
#[cfg(any(target_os = "linux", test))]
fn has_typing_keys(bitmap: &str, word_bits: usize) -> bool {
    let words: Vec<_> = bitmap.split_whitespace().rev().collect();
    [28usize, 30, 32, 44, 57].iter().all(|&key| {
        words.get(key / word_bits)
            .and_then(|word| u64::from_str_radix(word, 16).ok())
            .is_some_and(|bits| bits & (1u64 << (key % word_bits)) != 0)
    })
}

#[cfg(target_os = "linux")]
pub fn keyboard_connected() -> bool {
    let laptop = std::fs::read_to_string("/sys/class/dmi/id/chassis_type")
        .is_ok_and(|kind| matches!(kind.trim(), "8" | "9" | "10" | "14" | "30" | "31" | "32"));
    let Ok(devices) = std::fs::read_dir("/sys/class/input") else { return false; };
    devices.flatten().any(|device| {
        if !device.file_name().to_string_lossy().starts_with("input") { return false; }
        let path = device.path();
        // Em desktops, i8042 pode anunciar um teclado PS/2 sem nada conectado.
        let internal = path.canonicalize().is_ok_and(|p| p.to_string_lossy().contains("/i8042/"));
        if internal && !laptop { return false; }
        std::fs::read_to_string(path.join("capabilities/key"))
            .is_ok_and(|bits| has_typing_keys(&bits, usize::BITS as usize))
    })
}

#[cfg(not(target_os = "linux"))]
pub fn keyboard_connected() -> bool { true }

#[cfg(test)]
mod keyboard_tests {
    use super::has_typing_keys;
    #[test]
    fn identifies_keyboard_but_not_encoder_or_hotkeys() {
        assert!(has_typing_keys("402000002 3803078f800d001 feffffdfffefffff fffffffffffffffe", 64));
        assert!(!has_typing_keys("4000 0 0", 64));
        assert!(!has_typing_keys("0", 64));
        assert!(!has_typing_keys("not-hex", 64));
        assert!(!has_typing_keys("10000000", 64));
    }
    #[test]
    fn understands_32_bit_kernel_bitmaps() {
        let bits = [28u32, 30, 32, 44, 57].iter().fold(0u64, |bits, key| bits | (1u64 << key));
        assert!(has_typing_keys(&format!("{:x} {:x}", bits >> 32, bits as u32), 32));
    }
}

#[cfg(target_os = "linux")]
pub fn volume_step(code: u16) -> Option<i32> {
    let matches = |name| std::env::var(name).ok().and_then(|v| v.parse::<u16>().ok()) == Some(code);
    if matches("PALCO_VOLUME_DOWN_CODE") { Some(-5) }
    else if matches("PALCO_VOLUME_UP_CODE") { Some(5) }
    else { None }
}

#[cfg(target_os = "linux")]
pub fn adjust_system_volume(step: i32) {
    use std::{process::Command, sync::{OnceLock, mpsc}, thread};
    static SEND: OnceLock<mpsc::SyncSender<i32>> = OnceLock::new();
    let send = SEND.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<i32>(8);
        thread::spawn(move || {
            while let Ok(step) = rx.recv() {
                let Ok(output) = Command::new("pactl").args(["get-sink-volume", "@DEFAULT_SINK@"]).output() else { continue; };
                if !output.status.success() { continue; }
                let text = String::from_utf8_lossy(&output.stdout);
                let Some(current) = text.split_whitespace().find_map(|v| v.strip_suffix('%').and_then(|v| v.parse::<i32>().ok())) else { continue; };
                let next = (current + step).clamp(0, 100);
                let _ = Command::new("pactl").args(["set-sink-volume", "@DEFAULT_SINK@", &format!("{next}%")]).status();
            }
        });
        tx
    });
    let _ = send.try_send(step);
}
