//! Récepteur du flux SWEX (plugin `swex-plugin/swrayon-live.js`) : chaque évènement reçu est
//! ajouté à `events.jsonl`, et la réponse d'un login devient `profile.json`, un export SWEX
//! complet que les autres commandes lisent avec `--export`. Voir `docs/integration-jeu.md`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde_json::Value;

/// Les commandes dont la réponse est le profil complet du compte (comme `profile-export` de SWEX).
const LOGINS: [&str; 2] = ["HubUserLogin", "GuestLogin"];

/// Ce qu'un évènement a produit.
#[derive(Debug, PartialEq)]
pub struct Recorded {
    pub command: String,
    /// `profile.json` a été réécrit.
    pub profile: bool,
}

/// Enregistre un évènement du plugin dans `out` : une ligne dans `events.jsonl`, et
/// `profile.json` pour un login. Le jeton de session est retiré même si le plugin l'a laissé.
pub fn record(body: &str, out: &Path) -> Result<Recorded, String> {
    let mut event: Value = serde_json::from_str(body).map_err(|e| format!("Invalid event: {e}"))?;
    strip_session(&mut event);
    let command = event
        .get("command")
        .and_then(Value::as_str)
        .ok_or("Event without a command")?
        .to_string();
    fs::create_dir_all(out).map_err(|e| format!("Cannot create {}: {e}", out.display()))?;

    // ponytail: un seul events.jsonl sans rotation ; il grossit de plusieurs Mo par login.
    let journal = out.join("events.jsonl");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&journal)
        .map_err(|e| format!("Cannot open {}: {e}", journal.display()))?;
    writeln!(file, "{event}").map_err(|e| format!("Cannot write {}: {e}", journal.display()))?;

    let profile = LOGINS.contains(&command.as_str())
        && event
            .pointer("/resp/unit_list")
            .is_some_and(Value::is_array);
    if profile {
        // Écrit à côté puis renommé : un lecteur ne voit jamais un profil à moitié écrit.
        let tmp = out.join("profile.json.tmp");
        let text = serde_json::to_string(&event["resp"]).map_err(|e| e.to_string())?;
        fs::write(&tmp, text).map_err(|e| format!("Cannot write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, out.join("profile.json"))
            .map_err(|e| format!("Cannot write profile.json: {e}"))?;
    }
    Ok(Recorded { command, profile })
}

fn strip_session(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("session_key");
            map.values_mut().for_each(strip_session);
        }
        Value::Array(items) => items.iter_mut().for_each(strip_session),
        _ => {}
    }
}

/// Écoute `addr` et enregistre chaque `POST /event` dans `out`, jusqu'à l'arrêt du processus.
// ponytail: aucune authentification : quiconque joint le port peut écrire ; le port n'est ouvert
// que sur l'interface Tailscale (pare-feu NixOS).
pub fn serve(addr: &str, out: &Path, mut on_event: impl FnMut(&Recorded)) -> Result<(), String> {
    let server =
        tiny_http::Server::http(addr).map_err(|e| format!("Cannot listen on {addr}: {e}"))?;
    for mut request in server.incoming_requests() {
        let status = if request.method() == &tiny_http::Method::Post && request.url() == "/event" {
            let mut body = String::new();
            match request.as_reader().read_to_string(&mut body) {
                Ok(_) => match record(&body, out) {
                    Ok(recorded) => {
                        on_event(&recorded);
                        204
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        400
                    }
                },
                Err(e) => {
                    eprintln!("Cannot read the request: {e}");
                    400
                }
            }
        } else {
            404
        };
        let _ = request.respond(tiny_http::Response::empty(status));
    }
    Ok(())
}
