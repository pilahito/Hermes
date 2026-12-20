//! Hermes: autoclicker propio en Rust para Linux (Hyprland, Wayland y X11).
//!
//!   hermes            abre la ventana
//!   hermes alternar   empieza o para (para un atajo de teclado)
//!   hermes parar      para
//!   hermes punto      añade la posición del ratón como paso de la secuencia
//!   hermes estado     dice si está clicando y cuántos clics lleva

mod app;
mod ipc;
mod motor;
mod perfil;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        None => app::abrir(),
        Some("-h") | Some("--help") | Some("ayuda") => {
            println!("Hermes {}\n\n  hermes            abre la ventana\n  hermes alternar   empieza o para\n  hermes parar      para\n  hermes punto      añade la posición del ratón a la secuencia\n  hermes estado     cómo va", env!("CARGO_PKG_VERSION"));
        }
        Some(orden) => match ipc::enviar(orden) {
            Ok(r) => println!("{r}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
    }
}
