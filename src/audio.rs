use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::{OnceLock, RwLock}, process::Command};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub music: u32,
    pub microphones: [u32; 2],
    pub effects: u32,
    pub style: usize,
    pub profile: usize,
    pub output: String,
    pub output_label: String,
    pub direct_monitor: bool,
    pub direct_trim_db: [i32;2],
    pub light_noise_reduction: bool,
}
impl Default for Settings {
    fn default() -> Self { Self { music: 75, microphones: [100,100], effects: 70, style: 0, profile: 0, output: String::new(), output_label: "Saída padrão".into(), direct_monitor: false, direct_trim_db: [0,-6], light_noise_reduction: true } }
}
static STATE: OnceLock<RwLock<Settings>> = OnceLock::new();
static PATH: OnceLock<PathBuf> = OnceLock::new();
static DIRECT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn init(path: PathBuf) {
    let mut settings: Settings = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    settings.music = settings.music.min(100);
    settings.effects = settings.effects.min(100);
    settings.microphones.iter_mut().for_each(|v| *v = (*v).min(100));
    settings.style %= 3; settings.profile %= 3;
    let _ = PATH.set(path); let _ = STATE.set(RwLock::new(settings));
    configure_direct_monitor(&self::settings());
    apply_output();
}
pub fn settings() -> Settings { STATE.get_or_init(|| RwLock::new(Settings::default())).read().unwrap().clone() }
pub fn rows() -> Vec<String> {
    let s = settings();
    vec![format!("Música                         {}%",s.music), format!("Microfone 1                   {}%",s.microphones[0]), format!("Microfone 2                   {}%",s.microphones[1]),format!("Efeitos                          {}%",s.effects),format!("Estilo dos efeitos            {}",["Arcade","Suave","Clássico"][s.style]),format!("Perfil da música             {}",["Equilibrado","Voz","Graves"][s.profile]),format!("Saída                            {}",s.output_label),format!("Ruído nas pausas             {}",if s.light_noise_reduction {"Leve"} else {"Desligado"}),"Voltar".into()]
}
pub fn change(index: usize, delta: i32) -> Result<(), Box<dyn std::error::Error>> {
    let mut s = settings();
    let adjust = |v:u32| (v as i32 + delta*5).clamp(0,100) as u32;
    match index {
        0=>s.music=adjust(s.music), 1|2=>s.microphones[index-1]=adjust(s.microphones[index-1]),3=>s.effects=adjust(s.effects),
        4=>s.style=(s.style as i32+delta).rem_euclid(3) as usize,
        5=>s.profile=(s.profile as i32+delta).rem_euclid(3) as usize,
        6=>{
            let output=Command::new("pactl").args(["-f","json","list","sinks"]).output()?;
            if !output.status.success() { return Err("Não foi possível listar as saídas".into()); }
            let sinks: Vec<serde_json::Value>=serde_json::from_slice(&output.stdout)?;
            if sinks.is_empty() { return Err("Nenhuma saída disponível".into()); }
            let current=sinks.iter().position(|v| v["name"].as_str()==Some(s.output.as_str())).unwrap_or(0);
            let next=(current as i32+delta).rem_euclid(sinks.len() as i32) as usize;
            s.output=sinks[next]["name"].as_str().unwrap_or("").into();
            s.output_label=sinks[next]["description"].as_str().unwrap_or("Saída de áudio").into();
        }, 7=>s.light_noise_reduction=!s.light_noise_reduction, _=>return Ok(())
    }
    if let Some(path)=PATH.get() {
        let mut file=tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer(&mut file,&s)?; file.persist(path)?;
    }
    *STATE.get().unwrap().write().unwrap()=s;
    if index==6 { apply_output(); }
    else if matches!(index,1|2|7) { configure_direct_monitor(&settings()); }
    Ok(())
}
pub fn apply_output() {
    let s=settings();
    if s.output.is_empty() { configure_direct_monitor(&s); return; }
    std::thread::spawn(move || {
        let result=Command::new("pactl").args(["set-default-sink",&s.output]).status();
        if !result.is_ok_and(|r|r.success()) { return; }
        configure_direct_monitor(&s);
        if let Ok(output)=Command::new("pactl").args(["-f","json","list","sink-inputs"]).output() {
            if let Ok(streams)=serde_json::from_slice::<Vec<serde_json::Value>>(&output.stdout) {
                for stream in streams {
                    let app=stream["properties"]["application.name"].as_str().unwrap_or("");
                    let name=stream["properties"]["media.name"].as_str().unwrap_or("");
                    if app.contains("mpv") || name.contains("Palco") {
                        let _=Command::new("pactl").args(["move-sink-input",&stream["index"].to_string(),&s.output]).status();
                    }
                }
            }
        }
    });
}
pub fn direct_monitor_active() -> bool { DIRECT.load(std::sync::atomic::Ordering::Relaxed) }
fn direct_level(volume:u32, trim:i32)->Option<u32> {
    if volume==0 {return None;}
    let db=trim as f32+20.0*(volume as f32/80.0).log10();
    Some(((db+34.5)/1.5).round().clamp(0.0,31.0) as u32)
}
fn configure_direct_monitor(s:&Settings) {
    let pch=std::env::var("PALCO_AUDIO_PROFILE").is_ok_and(|v|v=="pch-dual");
    if !pch {return;}
    let output=if s.output.is_empty() {
        Command::new("pactl").arg("get-default-sink").output().ok()
            .filter(|o|o.status.success()).map(|o|String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default()
    } else {s.output.clone()};
    let enabled=s.direct_monitor && output.contains("pci-0000_00_1f.3.analog-stereo");
    let run=|args:&[&str]|Command::new("amixer").args(["-q","-c","PCH"]).args(args).status().is_ok_and(|r|r.success());
    if enabled {
        let mut success=true;
        for (i,name) in ["Rear Mic","Line"].iter().enumerate() {
            if let Some(level)=direct_level(s.microphones[i],s.direct_trim_db[i]) {
                success &= run(&["sset",name,&level.to_string(),"unmute"]);
            } else { success &= run(&["sset",name,"mute"]); }
        }
        success &= run(&["sset","Loopback Mixing","Enabled"]);
        DIRECT.store(success,std::sync::atomic::Ordering::Relaxed);
    } else if DIRECT.swap(false,std::sync::atomic::Ordering::Relaxed) {
        run(&["sset","Rear Mic","mute"]);run(&["sset","Line","mute"]);
        run(&["sset","Loopback Mixing","Disabled"]);
    }
}
pub fn music_filter() -> &'static str {
    match settings().profile { 1=>"lavfi=[highpass=f=100,equalizer=f=2200:t=q:w=1:g=3]",2=>"lavfi=[equalizer=f=120:t=q:w=1:g=5]",_=>"" }
}
// Dois passos de 1,5 dB no silêncio; fala restaura o ganho no bloco seguinte.
#[derive(Default)]
struct NoiseEnvelope { quiet_frames:u32 }
impl NoiseEnvelope {
    fn update(&mut self, rms:f32)->u32 {
        if rms>0.003 {self.quiet_frames=0;} else {self.quiet_frames=self.quiet_frames.saturating_add(1);}
        if self.quiet_frames>=20 {2} else if self.quiet_frames>=16 {1} else {0}
    }
}
fn frame_rms(bytes:&[u8])->f32 {
    let n=(bytes.len()/2).max(1) as f32;
    let mean=bytes.chunks_exact(2).map(|p|i16::from_le_bytes([p[0],p[1]]) as f32/32768.0).sum::<f32>()/n;
    (bytes.chunks_exact(2).map(|p|{let v=i16::from_le_bytes([p[0],p[1]]) as f32/32768.0-mean;v*v}).sum::<f32>()/n).sqrt()
}
#[derive(Default)]
pub struct DirectNoise { envelope:NoiseEnvelope, last_level:Option<u32> }
impl DirectNoise {
    pub fn frame(&mut self, bytes:&[u8],index:usize) {
        let s=settings();
        let attenuation=if s.light_noise_reduction {self.envelope.update(frame_rms(bytes))} else {0};
        let Some(base)=direct_level(s.microphones[index],s.direct_trim_db[index]) else {return;};
        let level=base.saturating_sub(attenuation);
        if self.last_level==Some(level) {return;}
        let name=if index==0 {"Rear Mic"} else {"Line"};
        if Command::new("amixer").args(["-q","-c","PCH","sset",name,&level.to_string()]).status().is_ok_and(|r|r.success()) {self.last_level=Some(level);}
    }
}
// Estado por microfone; remove DC e limita os picos do retorno sem alterar a análise.
#[derive(Default)]
pub struct Monitor { previous: f32, high: f32, low: f32, noise:NoiseEnvelope }
impl Monitor {
    pub fn frame(&mut self, bytes:&[u8], index:usize)->Vec<u8> {
        let s=settings();
        let reduction=if s.light_noise_reduction {self.noise.update(frame_rms(bytes))} else {0};
        let gain=6.0*s.microphones[index.min(1)] as f32/100.0*10f32.powf(-(reduction as f32)*1.5/20.0);
        let coefficient=if s.profile==1 {0.95} else {0.985};
        let mut out=Vec::with_capacity(bytes.len());
        for pair in bytes.chunks_exact(2) {
            let input=i16::from_le_bytes([pair[0],pair[1]]) as f32/32768.0;
            self.high=coefficient*(self.high+input-self.previous); self.previous=input;
            self.low+=0.06*(self.high-self.low);
            let shaped=if s.profile==2 {self.high+self.low*0.6} else {self.high};
            let value=((shaped*gain).tanh()*0.9*32767.0) as i16;
            out.extend_from_slice(&value.to_le_bytes());
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn monitor_removes_dc_and_bounds_peaks() {
        let mut monitor=Monitor::default();
        let raw:Vec<u8>=(0..16000).flat_map(|_|32767i16.to_le_bytes()).collect();
        let output=monitor.frame(&raw,0);
        assert!(output.chunks_exact(2).all(|p|i16::from_le_bytes([p[0],p[1]]).abs()<=29491));
        assert!(i16::from_le_bytes(output[output.len()-2..].try_into().unwrap()).abs()<10);
    }
}

#[cfg(test)]
mod direct_tests {
    use super::*;
    #[test] fn preserves_the_measured_balance_and_volume_steps() {
        assert_eq!(direct_level(80,0),Some(23));
        assert_eq!(direct_level(80,-6),Some(19));
        assert_eq!(direct_level(0,-6),None);
        assert!(direct_level(40,-6)<direct_level(80,-6));
        assert_eq!(direct_level(100,50),Some(31));
    }
}

#[cfg(test)]
mod noise_tests {
    use super::*;
    #[test] fn reduction_is_light_and_opens_in_one_block() {
        let mut envelope=NoiseEnvelope::default();
        for _ in 0..30 {assert!(envelope.update(0.0002)<=2);}
        assert_eq!(envelope.update(0.0002),2);
        assert_eq!(envelope.update(0.01),0);
        assert_eq!(envelope.update(0.0002),0);
    }
    #[test] fn dc_does_not_open_the_noise_reduction() {
        let input:Vec<u8>=(0..256).flat_map(|_|300i16.to_le_bytes()).collect();
        assert!(frame_rms(&input)<0.00001);
    }
}
