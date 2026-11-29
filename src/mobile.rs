use std::{
    net::SocketAddr,
    sync::mpsc::SyncSender,
    thread,
    time::{Duration, Instant},
};
use tiny_http::{Method, Response, Server};

#[derive(Default, serde::Serialize)]
pub struct State {
    pub library: Vec<String>,
    pub queue: Vec<String>,
    pub current: Option<String>,
}

pub fn start(
    addr: SocketAddr,
    pin: String,
    send: SyncSender<usize>,
    state: std::sync::Arc<std::sync::Mutex<State>>,
) -> Result<(), String> {
    let server = Server::http(addr).map_err(|e| e.to_string())?;
    thread::spawn(move || {
        let mut last = Instant::now() - Duration::from_secs(1);
        for mut request in server.incoming_requests() {
            if request.method() == &Method::Get && request.url() == "/estado" {
                let json = serde_json::to_string(&*state.lock().expect("estado do gabinete"))
                    .unwrap_or_default();
                let header = tiny_http::Header::from_bytes(
                    "Content-Type",
                    "application/json; charset=utf-8",
                )
                .unwrap();
                let _ = request.respond(Response::from_string(json).with_header(header));
                continue;
            }
            let (code, body) = match (request.method(), request.url()) {
                (&Method::Get, "/") => (200, PAGE),
                (&Method::Post, "/fila") if last.elapsed() < Duration::from_millis(400) => {
                    (429, "Aguarde e tente novamente.")
                }
                (&Method::Post, "/fila") => {
                    last = Instant::now();
                    let mut body = String::new();
                    let result =
                        std::io::Read::take(request.as_reader(), 100).read_to_string(&mut body);
                    let entry = body
                        .split_once('\n')
                        .filter(|(candidate, _)| *candidate == pin)
                        .and_then(|(_, number)| number.trim().parse::<usize>().ok());
                    match (result, entry) {
                        (Ok(_), Some(number))
                            if number > 0
                                && number
                                    <= state.lock().expect("estado do gabinete").library.len()
                                && send.try_send(number - 1).is_ok() =>
                        {
                            (202, "Pedido recebido pelo gabinete.")
                        }
                        _ => (400, "PIN ou número inválido, ou fila de pedidos ocupada."),
                    }
                }
                _ => (404, "Página indisponível."),
            };
            let content = if code == 200 {
                "text/html; charset=utf-8"
            } else {
                "text/plain; charset=utf-8"
            };
            let header = tiny_http::Header::from_bytes("Content-Type", content).unwrap();
            let _ = request.respond(
                Response::from_string(body)
                    .with_status_code(code)
                    .with_header(header),
            );
        }
    });
    Ok(())
}

use std::io::Read;

const PAGE: &str = r#"<!doctype html><html lang="pt-BR"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Fila do Palco</title><style>body{margin:2rem auto;padding:1rem;max-width:30rem;background:#181229;color:white;font:20px system-ui}input,button{display:block;font:inherit;margin:.5rem 0 1rem;padding:.6rem;max-width:90%}button{background:#f6a9ed;border:0;border-radius:.4rem}</style><h1>Fila do Palco</h1><p id="current"></p><label>Buscar na biblioteca<input id="query" type="search"></label><ul id="songs"></ul><h2>Na fila</h2><ol id="queue"></ol><form><label>PIN<input id="pin" type="password" required maxlength="12" inputmode="numeric"></label><label>Número da música<input id="track" type="number" min="1" required></label><button>Adicionar à fila</button></form><p id="result" role="status"></p><script>
const el=id=>document.getElementById(id);
let state={library:[],queue:[]};
function draw(){
 el('current').textContent=state.current?'Tocando: '+state.current:'';
 el('queue').replaceChildren(...state.queue.map(title=>{const li=document.createElement('li');li.textContent=title;return li}));
 const query=el('query').value.toLocaleLowerCase();
 el('songs').replaceChildren(...state.library.flatMap((title,i)=>{
  if(!title.toLocaleLowerCase().includes(query))return [];
  const li=document.createElement('li'), button=document.createElement('button');
  button.type='button';button.textContent=title;button.onclick=()=>{el('track').value=i+1;el('pin').focus()};li.append(button);return [li]
 }));
}
async function refresh(){try{const response=await fetch('/estado');if(response.ok){state=await response.json();draw()}}catch{}}
el('query').oninput=draw;refresh();setInterval(refresh,3000);
document.querySelector('form').onsubmit=async e=>{e.preventDefault();try{const r=await fetch('/fila',{method:'POST',body:pin.value+'\n'+track.value});result.textContent=await r.text()}catch{result.textContent='Gabinete indisponível.'}};</script></html>"#;
