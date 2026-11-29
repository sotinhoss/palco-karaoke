use std::{path::PathBuf, sync::mpsc, time::Duration};
pub enum Update { Progress(String), Complete(Vec<crate::media::Track>) }
pub fn pending()->bool {
    std::env::var_os("PALCO_IMPORT_PROGRESS").and_then(|p|std::fs::read(p).ok())
        .and_then(|b|serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|v|v["status"]=="copying")
}
pub fn watch(library:PathBuf)->Option<mpsc::Receiver<Update>> {
    let path=PathBuf::from(std::env::var_os("PALCO_IMPORT_PROGRESS")?);
    let (tx,rx)=mpsc::channel();
    std::thread::spawn(move || {
        let mut last=String::new();
        loop {
            if let Ok(raw)=std::fs::read(&path) {
                if let Ok(v)=serde_json::from_slice::<serde_json::Value>(&raw) {
                    let done=v["verified_bytes"].as_f64().unwrap_or(0.0)/1073741824.0;
                    let total=v["total_bytes"].as_f64().unwrap_or(0.0)/1073741824.0;
                    let state=v["status"].as_str().unwrap_or("");
                    if state=="complete" {
                        let tracks=crate::media::library(&library);
                        let _=tx.send(Update::Complete(tracks));break;
                    }
                    let message=if state=="needs_retry" {
                        format!("Importação precisa de revisão · {} arquivos com erro",v["errors"].as_array().map_or(0,Vec::len))
                    } else {format!("Copiando músicas para os internos · {done:.1} de {total:.1} GB verificados")};
                    if message!=last {last=message.clone();if tx.send(Update::Progress(message)).is_err(){break;}}
                    if state=="needs_retry" {break;}
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    Some(rx)
}
