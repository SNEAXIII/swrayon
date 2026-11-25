use swrayon::bestiary::Bestiary;

const USAGE: &str = "Usage : swrayon bestiaire | swrayon run <criteres.toml> [--export <fichier>]";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("bestiaire") => bestiaire(),
        _ => Err(USAGE.to_string()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn bestiaire() -> Result<(), String> {
    let bestiary = Bestiary::download()?;
    std::fs::create_dir_all("data").map_err(|e| format!("Impossible de créer data/ : {e}"))?;
    bestiary.save("data/bestiary.json")?;
    println!(
        "{} monstres écrits dans data/bestiary.json",
        bestiary.0.len()
    );
    Ok(())
}
