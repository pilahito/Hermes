//! Órdenes desde fuera (los atajos de Hyprland): `hermes alternar`, `hermes parar`,
//! `hermes punto`, `hermes estado`. La ventana escucha en un socket Unix propio.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

pub const ORDENES: [&str; 6] = ["alternar", "parar", "punto", "estado", "pulsar", "soltar"];

pub fn ruta_socket() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("hermes.sock")
}

/// Manda una orden a la ventana abierta y devuelve su respuesta.
pub fn enviar(orden: &str) -> Result<String, String> {
    let mut s = UnixStream::connect(ruta_socket())
        .map_err(|_| "Hermes no está abierto (ábrelo primero con `hermes`).".to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
    writeln!(s, "{orden}").map_err(|e| e.to_string())?;
    let mut respuesta = String::new();
    BufReader::new(s).read_line(&mut respuesta).map_err(|e| e.to_string())?;
    Ok(respuesta.trim().to_string())
}

/// Escucha órdenes en un hilo y las pasa a la ventana por `tx` junto con un canal de respuesta.
pub fn escuchar(tx: Sender<(String, Sender<String>)>) -> Result<(), String> {
    let ruta = ruta_socket();
    if UnixStream::connect(&ruta).is_ok() {
        return Err("Ya hay un Hermes abierto.".into());
    }
    let _ = std::fs::remove_file(&ruta);
    let oyente = UnixListener::bind(&ruta).map_err(|e| format!("No se pudo abrir {}: {e}", ruta.display()))?;
    std::thread::spawn(move || {
        for conexion in oyente.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || atender(conexion, tx));
        }
    });
    Ok(())
}

fn atender(conexion: UnixStream, tx: Sender<(String, Sender<String>)>) {
    let mut lector = BufReader::new(match conexion.try_clone() {
        Ok(c) => c,
        Err(_) => return,
    });
    let mut linea = String::new();
    if lector.read_line(&mut linea).is_err() {
        return;
    }
    let orden = linea.trim().to_string();
    let respuesta = if ORDENES.contains(&orden.as_str()) {
        let (rtx, rrx) = std::sync::mpsc::channel();
        if tx.send((orden, rtx)).is_err() {
            "Hermes se está cerrando".to_string()
        } else {
            rrx.recv_timeout(Duration::from_secs(2)).unwrap_or_else(|_| "sin respuesta".into())
        }
    } else {
        format!("Orden desconocida. Usa: {}", ORDENES.join(", "))
    };
    let mut c = conexion;
    let _ = writeln!(c, "{respuesta}");
}
