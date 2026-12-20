//! Perfiles de Hermes: qué clic, cada cuánto, dónde y cuántas veces.
//!
//! Se guardan en `~/.config/hermes/perfiles.json`, una carpeta propia: ninguna
//! actualización de otro programa la toca, y Hermes nunca la reescribe a valores
//! de fábrica si ya existe (si el archivo está roto, se aparta con otro nombre y
//! se avisa, en vez de pisarlo).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Boton {
    Izquierdo,
    Derecho,
    Central,
}

impl Boton {
    pub const TODOS: [Boton; 3] = [Boton::Izquierdo, Boton::Derecho, Boton::Central];
    pub fn nombre(self) -> &'static str {
        match self {
            Boton::Izquierdo => "Izquierdo",
            Boton::Derecho => "Derecho",
            Boton::Central => "Central",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Donde {
    /// Donde esté el ratón en cada clic.
    Actual,
    /// Siempre en un punto fijo del escritorio.
    Fijo,
    /// Recorre la lista de pasos grabados, en orden.
    Secuencia,
}

/// Un paso de una secuencia: ir a (x, y), clicar y esperar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paso {
    pub x: i32,
    pub y: i32,
    pub boton: Boton,
    /// Espera después de este paso, en milisegundos.
    pub espera_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Perfil {
    pub nombre: String,
    pub intervalo_ms: u64,
    /// Variación aleatoria máxima, en ms, que se suma o resta al intervalo.
    pub aleatorio_ms: u64,
    pub boton: Boton,
    pub doble: bool,
    /// 0 = sin límite (solo si el modo seguro está apagado).
    pub repeticiones: u32,
    pub donde: Donde,
    pub fijo_x: i32,
    pub fijo_y: i32,
    pub pasos: Vec<Paso>,
    /// Mantener el botón pulsado este tiempo en cada clic (0 = clic normal).
    pub mantener_ms: u64,
}

impl Default for Perfil {
    fn default() -> Self {
        Perfil {
            nombre: "Normal".into(),
            intervalo_ms: 150,
            aleatorio_ms: 0,
            boton: Boton::Izquierdo,
            doble: false,
            repeticiones: 3,
            donde: Donde::Actual,
            fijo_x: 0,
            fijo_y: 0,
            pasos: Vec::new(),
            mantener_ms: 0,
        }
    }
}

/// Cómo responde el atajo (como en XClicker): pulsar para empezar/parar, o clicar solo mientras se mantiene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModoAtajo {
    Normal,
    Mantener,
}

/// Lo mínimo entre clics: por debajo, un programa o un juego puede colgarse.
pub const INTERVALO_MINIMO_MS: u64 = 10;
/// Con el modo seguro, nunca más de estos clics seguidos.
pub const LIMITE_SEGURO: u32 = 1000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub perfiles: Vec<Perfil>,
    pub activo: usize,
    /// Modo seguro: obliga a un número de repeticiones finito (máx. LIMITE_SEGURO).
    pub modo_seguro: bool,
    /// Espera antes de empezar, para que te dé tiempo a apartar las manos.
    pub cuenta_atras_ms: u64,
    pub modo_atajo: ModoAtajo,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            perfiles: vec![
                Perfil::default(),
                Perfil { nombre: "Rápido".into(), intervalo_ms: 40, repeticiones: 100, ..Perfil::default() },
            ],
            activo: 0,
            modo_seguro: true,
            cuenta_atras_ms: 1000,
            modo_atajo: ModoAtajo::Normal,
        }
    }
}

impl Ajustes {
    pub fn perfil(&self) -> &Perfil {
        &self.perfiles[self.activo.min(self.perfiles.len().saturating_sub(1))]
    }

    /// Deja los valores dentro de lo razonable (sin perder lo que puso el usuario).
    pub fn sanear(&mut self) {
        if self.perfiles.is_empty() {
            self.perfiles.push(Perfil::default());
        }
        if self.activo >= self.perfiles.len() {
            self.activo = 0;
        }
        for p in &mut self.perfiles {
            p.intervalo_ms = p.intervalo_ms.max(INTERVALO_MINIMO_MS);
            p.aleatorio_ms = p.aleatorio_ms.min(p.intervalo_ms.saturating_sub(INTERVALO_MINIMO_MS));
            if self.modo_seguro && (p.repeticiones == 0 || p.repeticiones > LIMITE_SEGURO) {
                p.repeticiones = LIMITE_SEGURO;
            }
            p.mantener_ms = p.mantener_ms.min(60_000);
            for paso in &mut p.pasos {
                paso.espera_ms = paso.espera_ms.max(INTERVALO_MINIMO_MS);
            }
        }
    }
}

pub fn carpeta() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("hermes")
}

pub fn ruta() -> PathBuf {
    carpeta().join("perfiles.json")
}

/// Carga los ajustes. Devuelve también un aviso si hubo que apartar un archivo roto.
pub fn cargar_de(ruta: &Path) -> (Ajustes, Option<String>) {
    match std::fs::read_to_string(ruta) {
        Ok(texto) => match serde_json::from_str::<Ajustes>(&texto) {
            Ok(mut a) => {
                a.sanear();
                (a, None)
            }
            Err(e) => {
                let apartado = ruta.with_extension("json.roto");
                let _ = std::fs::rename(ruta, &apartado);
                let mut a = Ajustes::default();
                a.sanear();
                (a, Some(format!("perfiles.json no se pudo leer ({e}); lo aparté como {}", apartado.display())))
            }
        },
        Err(_) => {
            let mut a = Ajustes::default();
            a.sanear();
            (a, None)
        }
    }
}

pub fn guardar_en(ruta: &Path, ajustes: &Ajustes) -> Result<(), String> {
    if let Some(dir) = ruta.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    }
    let texto = serde_json::to_string_pretty(ajustes).map_err(|e| e.to_string())?;
    // Escribe aparte y renombra: si se corta a medias, el archivo bueno sigue ahí.
    let temporal = ruta.with_extension("json.tmp");
    std::fs::write(&temporal, texto).map_err(|e| format!("No se pudo guardar: {e}"))?;
    std::fs::rename(&temporal, ruta).map_err(|e| format!("No se pudo guardar: {e}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tmp(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hermes-prueba-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("perfiles.json")
    }

    #[test]
    fn sin_archivo_da_valores_de_fabrica() {
        let (a, aviso) = cargar_de(&tmp("nada"));
        assert!(aviso.is_none());
        assert!(a.modo_seguro);
        assert_eq!(a.perfiles.len(), 2);
    }

    #[test]
    fn guarda_y_carga_igual() {
        let r = tmp("ida-vuelta");
        let mut a = Ajustes::default();
        a.perfiles[0].nombre = "Mío".into();
        a.perfiles[0].donde = Donde::Secuencia;
        a.perfiles[0].pasos.push(Paso { x: 10, y: 20, boton: Boton::Derecho, espera_ms: 300 });
        guardar_en(&r, &a).unwrap();
        let (b, _) = cargar_de(&r);
        assert_eq!(a, b);
    }

    #[test]
    fn archivo_roto_se_aparta_y_no_se_pierde() {
        let r = tmp("roto");
        std::fs::write(&r, "{esto no es json").unwrap();
        let (_, aviso) = cargar_de(&r);
        assert!(aviso.is_some());
        assert!(r.with_extension("json.roto").exists());
    }

    #[test]
    fn modo_seguro_limita_repeticiones_infinitas() {
        let mut a = Ajustes::default();
        a.perfiles[0].repeticiones = 0;
        a.perfiles[0].intervalo_ms = 1;
        a.sanear();
        assert_eq!(a.perfiles[0].repeticiones, LIMITE_SEGURO);
        assert_eq!(a.perfiles[0].intervalo_ms, INTERVALO_MINIMO_MS);
    }

    #[test]
    fn sin_modo_seguro_permite_sin_limite() {
        let mut a = Ajustes { modo_seguro: false, ..Ajustes::default() };
        a.perfiles[0].repeticiones = 0;
        a.sanear();
        assert_eq!(a.perfiles[0].repeticiones, 0);
    }

    #[test]
    fn archivo_antiguo_sin_campos_nuevos_se_lee() {
        let r = tmp("antiguo");
        std::fs::write(&r, r#"{"perfiles":[{"nombre":"Viejo","intervalo_ms":200}]}"#).unwrap();
        let (a, aviso) = cargar_de(&r);
        assert!(aviso.is_none());
        assert_eq!(a.perfiles[0].nombre, "Viejo");
        assert_eq!(a.perfiles[0].intervalo_ms, 200);
    }
}
