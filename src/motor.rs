//! El motor de clics: un ratón virtual propio (uinput) y un hilo que clica.
//!
//! El ratón virtual se llama `hermes-raton`. Para ir a un punto exacto, primero
//! se lleva el cursor a la esquina superior izquierda del escritorio y luego se
//! mueve lo justo; eso solo es exacto si ese ratón no tiene aceleración (en
//! Hyprland: `hl.device({ name = "hermes-raton", accel_profile = "flat", sensitivity = 0 })`).

use crate::perfil::{Ajustes, Boton, Donde, Perfil};
use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{AttributeSet, EventType, InputEvent, Key, RelativeAxisType};
use rand::Rng;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub const NOMBRE_DISPOSITIVO: &str = "hermes-raton";

pub struct Raton {
    dev: VirtualDevice,
}

impl Raton {
    pub fn nuevo() -> Result<Raton, String> {
        let mut teclas = AttributeSet::<Key>::new();
        teclas.insert(Key::BTN_LEFT);
        teclas.insert(Key::BTN_RIGHT);
        teclas.insert(Key::BTN_MIDDLE);
        let mut ejes = AttributeSet::<RelativeAxisType>::new();
        ejes.insert(RelativeAxisType::REL_X);
        ejes.insert(RelativeAxisType::REL_Y);
        let dev = VirtualDeviceBuilder::new()
            .and_then(|b| b.name(NOMBRE_DISPOSITIVO).with_keys(&teclas))
            .and_then(|b| b.with_relative_axes(&ejes))
            .and_then(|b| b.build())
            .map_err(|e| {
                format!(
                    "No se pudo crear el ratón virtual ({e}). Tu usuario necesita poder escribir en /dev/uinput."
                )
            })?;
        Ok(Raton { dev })
    }

    fn codigo(b: Boton) -> u16 {
        match b {
            Boton::Izquierdo => Key::BTN_LEFT.code(),
            Boton::Derecho => Key::BTN_RIGHT.code(),
            Boton::Central => Key::BTN_MIDDLE.code(),
        }
    }

    pub fn clic(&mut self, b: Boton, doble: bool, mantener_ms: u64) -> Result<(), String> {
        let c = Self::codigo(b);
        let veces = if doble { 2 } else { 1 };
        for i in 0..veces {
            self.dev
                .emit(&[InputEvent::new(EventType::KEY, c, 1)])
                .map_err(|e| format!("No se pudo clicar: {e}"))?;
            if mantener_ms > 0 {
                thread::sleep(Duration::from_millis(mantener_ms));
            }
            self.dev
                .emit(&[InputEvent::new(EventType::KEY, c, 0)])
                .map_err(|e| format!("No se pudo clicar: {e}"))?;
            if i + 1 < veces {
                thread::sleep(Duration::from_millis(40));
            }
        }
        Ok(())
    }

    fn mover_rel(&mut self, dx: i32, dy: i32) -> Result<(), String> {
        self.dev
            .emit(&[
                InputEvent::new(EventType::RELATIVE, RelativeAxisType::REL_X.0, dx),
                InputEvent::new(EventType::RELATIVE, RelativeAxisType::REL_Y.0, dy),
            ])
            .map_err(|e| format!("No se pudo mover el ratón: {e}"))
    }

    /// Lleva el cursor a (x, y) del escritorio: esquina y luego el desplazamiento.
    pub fn ir_a(&mut self, x: i32, y: i32) -> Result<(), String> {
        for _ in 0..4 {
            self.mover_rel(-8000, -8000)?;
        }
        thread::sleep(Duration::from_millis(8));
        // En trozos, por si el compositor recorta saltos muy grandes.
        let (mut rx, mut ry) = (x.max(0), y.max(0));
        while rx > 0 || ry > 0 {
            let (px, py) = (rx.min(2000), ry.min(2000));
            self.mover_rel(px, py)?;
            rx -= px;
            ry -= py;
        }
        thread::sleep(Duration::from_millis(8));
        Ok(())
    }
}

/// Posición actual del cursor según Hyprland (`hyprctl cursorpos`), para grabar pasos.
pub fn posicion_cursor() -> Option<(i32, i32)> {
    let salida = std::process::Command::new("hyprctl").arg("cursorpos").output().ok()?;
    let texto = String::from_utf8_lossy(&salida.stdout);
    let mut partes = texto.trim().split(',').map(|s| s.trim().parse::<i32>());
    match (partes.next(), partes.next()) {
        (Some(Ok(x)), Some(Ok(y))) => Some((x, y)),
        _ => None,
    }
}

/// Espera con variación aleatoria: intervalo ± aleatorio, nunca por debajo del mínimo.
pub fn espera_ms(intervalo: u64, aleatorio: u64, rng: &mut impl Rng) -> u64 {
    if aleatorio == 0 {
        return intervalo;
    }
    let delta = rng.gen_range(0..=aleatorio * 2) as i64 - aleatorio as i64;
    ((intervalo as i64 + delta).max(crate::perfil::INTERVALO_MINIMO_MS as i64)) as u64
}

/// Estado compartido entre la ventana, los atajos y el hilo que clica.
#[derive(Default)]
pub struct Estado {
    pub corriendo: AtomicBool,
    pub clics: AtomicU32,
    pub mensaje: Mutex<String>,
}

pub type Compartido = Arc<Estado>;

/// Arranca un recorrido con el perfil activo. Si ya hay uno, no hace nada.
pub fn empezar(estado: &Compartido, ajustes: &Ajustes) {
    if estado.corriendo.swap(true, Ordering::SeqCst) {
        return;
    }
    estado.clics.store(0, Ordering::SeqCst);
    let perfil: Perfil = ajustes.perfil().clone();
    let cuenta_atras = ajustes.cuenta_atras_ms;
    let estado = estado.clone();
    thread::spawn(move || {
        let resultado = recorrer(&estado, &perfil, cuenta_atras);
        *estado.mensaje.lock().unwrap() = match resultado {
            Ok(n) => format!("Terminado: {n} clics."),
            Err(e) => e,
        };
        estado.corriendo.store(false, Ordering::SeqCst);
    });
}

pub fn parar(estado: &Compartido) {
    estado.corriendo.store(false, Ordering::SeqCst);
}

/// Duerme en trozos cortos para poder parar en seguida.
fn dormir(estado: &Estado, ms: u64) -> bool {
    let mut quedan = ms;
    while quedan > 0 {
        if !estado.corriendo.load(Ordering::SeqCst) {
            return false;
        }
        let t = quedan.min(20);
        thread::sleep(Duration::from_millis(t));
        quedan -= t;
    }
    estado.corriendo.load(Ordering::SeqCst)
}

fn recorrer(estado: &Estado, p: &Perfil, cuenta_atras: u64) -> Result<u32, String> {
    let mut raton = Raton::nuevo()?;
    // El compositor tarda un momento en ver el ratón nuevo.
    if !dormir(estado, cuenta_atras.max(300)) {
        return Ok(0);
    }
    let mut rng = rand::thread_rng();
    let limite = if p.repeticiones == 0 { u32::MAX } else { p.repeticiones };
    let mut hechos = 0u32;
    if p.donde == Donde::Secuencia && p.pasos.is_empty() {
        return Err("La secuencia no tiene pasos: graba alguno primero.".into());
    }
    'fuera: while hechos < limite {
        match p.donde {
            Donde::Actual => {
                raton.clic(p.boton, p.doble, p.mantener_ms)?;
                hechos += 1;
                estado.clics.store(hechos, Ordering::SeqCst);
                if !dormir(estado, espera_ms(p.intervalo_ms, p.aleatorio_ms, &mut rng)) {
                    break;
                }
            }
            Donde::Fijo => {
                raton.ir_a(p.fijo_x, p.fijo_y)?;
                raton.clic(p.boton, p.doble, p.mantener_ms)?;
                hechos += 1;
                estado.clics.store(hechos, Ordering::SeqCst);
                if !dormir(estado, espera_ms(p.intervalo_ms, p.aleatorio_ms, &mut rng)) {
                    break;
                }
            }
            Donde::Secuencia => {
                // Una vuelta entera a la secuencia cuenta como una repetición.
                for paso in &p.pasos {
                    raton.ir_a(paso.x, paso.y)?;
                    raton.clic(paso.boton, p.doble, p.mantener_ms)?;
                    estado.clics.store(hechos + 1, Ordering::SeqCst);
                    if !dormir(estado, espera_ms(paso.espera_ms, p.aleatorio_ms, &mut rng)) {
                        hechos += 1;
                        break 'fuera;
                    }
                }
                hechos += 1;
            }
        }
    }
    Ok(hechos)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn espera_sin_aleatorio_es_exacta() {
        let mut r = rand::rngs::StdRng::seed_from_u64(1);
        assert_eq!(espera_ms(150, 0, &mut r), 150);
    }

    #[test]
    fn espera_aleatoria_queda_en_el_rango() {
        let mut r = rand::rngs::StdRng::seed_from_u64(7);
        for _ in 0..1000 {
            let e = espera_ms(150, 30, &mut r);
            assert!((120..=180).contains(&e), "{e}");
        }
    }

    #[test]
    fn espera_nunca_baja_del_minimo() {
        let mut r = rand::rngs::StdRng::seed_from_u64(3);
        for _ in 0..1000 {
            assert!(espera_ms(12, 50, &mut r) >= crate::perfil::INTERVALO_MINIMO_MS);
        }
    }
}
