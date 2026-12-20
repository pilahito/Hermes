//! La ventana de Hermes (egui), en español, con la misma distribución que XClicker:
//! «Intervalo de clic» (horas, minutos, segundos, milisegundos), «Opciones» (botón,
//! tipo de clic, modo del atajo), las casillas de repetir, posición propia, intervalo
//! aleatorio y mantener pulsado, y abajo Empezar / Parar / Ajustes. Lo que XClicker no
//! tiene (perfiles y secuencias) va en un apartado plegable aparte.

use crate::ipc;
use crate::motor::{self, Compartido, Estado};
use crate::perfil::{self, Ajustes, Boton, Donde, ModoAtajo, Paso, Perfil, LIMITE_SEGURO};
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ACENTO: Color32 = Color32::from_rgb(0x62, 0xBA, 0xC6);
const ROJO: Color32 = Color32::from_rgb(0xE0, 0x6C, 0x75);

pub fn abrir() {
    let (tx, rx) = std::sync::mpsc::channel();
    let aviso_ipc = ipc::escuchar(tx).err();
    if aviso_ipc.as_deref() == Some("Ya hay un Hermes abierto.") {
        eprintln!("Ya hay un Hermes abierto.");
        return;
    }
    let (ajustes, aviso) = perfil::cargar_de(&perfil::ruta());
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Hermes")
            .with_app_id("hermes")
            .with_inner_size([520.0, 470.0])
            .with_min_inner_size([480.0, 420.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Hermes",
        opciones,
        Box::new(move |_cc| {
            Ok(Box::new(App {
                ajustes,
                estado: Arc::new(Estado::default()),
                ordenes: rx,
                aviso: aviso.or(aviso_ipc),
                guardado: Instant::now(),
                cambios: false,
                nombre_nuevo: String::new(),
                ver_ajustes: false,
            }))
        }),
    );
    let _ = std::fs::remove_file(ipc::ruta_socket());
}

struct App {
    ajustes: Ajustes,
    estado: Compartido,
    ordenes: Receiver<(String, Sender<String>)>,
    aviso: Option<String>,
    guardado: Instant,
    cambios: bool,
    nombre_nuevo: String,
    ver_ajustes: bool,
}

/// Parte un intervalo en ms en horas, minutos, segundos y milisegundos (como XClicker).
fn partir(ms: u64) -> (u64, u64, u64, u64) {
    (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

fn juntar(h: u64, m: u64, s: u64, ms: u64) -> u64 {
    h * 3_600_000 + m * 60_000 + s * 1000 + ms
}

fn marco(ui: &mut egui::Ui, titulo: &str, contenido: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(titulo).strong());
        ui.add_space(4.0);
        contenido(ui);
    });
}

impl App {
    fn corriendo(&self) -> bool {
        self.estado.corriendo.load(Ordering::SeqCst)
    }

    fn empezar(&mut self) -> String {
        if self.corriendo() {
            return "Ya está clicando".into();
        }
        self.ajustes.sanear();
        motor::empezar(&self.estado, &self.ajustes);
        format!("Empezando con «{}»", self.ajustes.perfil().nombre)
    }

    fn alternar(&mut self) -> String {
        if self.corriendo() {
            motor::parar(&self.estado);
            "Parado".into()
        } else {
            self.empezar()
        }
    }

    fn punto(&mut self) -> String {
        match motor::posicion_cursor() {
            Some((x, y)) => {
                let a = self.ajustes.activo;
                let p = &mut self.ajustes.perfiles[a];
                let espera = p.intervalo_ms;
                let boton = p.boton;
                p.pasos.push(Paso { x, y, boton, espera_ms: espera });
                p.donde = Donde::Secuencia;
                self.cambios = true;
                format!("Paso {} en {x},{y}", p.pasos.len())
            }
            None => "No pude leer la posición del ratón (hace falta Hyprland)".into(),
        }
    }

    fn atender_ordenes(&mut self) {
        while let Ok((orden, responder)) = self.ordenes.try_recv() {
            let mantener = self.ajustes.modo_atajo == ModoAtajo::Mantener;
            let r = match orden.as_str() {
                // El atajo al pulsarse: en modo normal alterna; en «mantener», empieza.
                "alternar" | "pulsar" => {
                    if mantener { self.empezar() } else { self.alternar() }
                }
                // El atajo al soltarse: solo para en modo «mantener».
                "soltar" => {
                    if mantener {
                        motor::parar(&self.estado);
                        "Parado".into()
                    } else {
                        "Modo normal: soltar no hace nada".into()
                    }
                }
                "parar" => {
                    motor::parar(&self.estado);
                    "Parado".into()
                }
                "punto" => self.punto(),
                _ => format!(
                    "{} · {} clics",
                    if self.corriendo() { "Clicando" } else { "Quieto" },
                    self.estado.clics.load(Ordering::SeqCst)
                ),
            };
            let _ = responder.send(r);
        }
    }

    fn guardar_si_toca(&mut self) {
        if self.cambios && self.guardado.elapsed() > Duration::from_millis(800) {
            self.ajustes.sanear();
            if let Err(e) = perfil::guardar_en(&perfil::ruta(), &self.ajustes) {
                self.aviso = Some(e);
            }
            self.cambios = false;
            self.guardado = Instant::now();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.atender_ordenes();
        let corriendo = self.corriendo();
        let mut cambio = false;

        // Barra de abajo: Empezar / Parar / Ajustes, y cómo va.
        egui::TopBottomPanel::bottom("botones").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let ancho = (ui.available_width() - 16.0) / 3.0;
                if ui
                    .add_enabled(!corriendo, egui::Button::new(RichText::new("Empezar (F10)").color(Color32::BLACK)).fill(ACENTO).min_size([ancho, 34.0].into()))
                    .clicked()
                {
                    self.empezar();
                }
                if ui
                    .add_enabled(corriendo, egui::Button::new(RichText::new("Parar").color(Color32::BLACK)).fill(ROJO).min_size([ancho, 34.0].into()))
                    .clicked()
                {
                    motor::parar(&self.estado);
                }
                if ui.add(egui::Button::new("Ajustes").min_size([ancho, 34.0].into())).clicked() {
                    self.ver_ajustes = !self.ver_ajustes;
                }
            });
            let clics = self.estado.clics.load(Ordering::SeqCst);
            let msg = self.estado.mensaje.lock().unwrap().clone();
            if corriendo {
                ui.label(RichText::new(format!("● Clicando… {clics} clics")).color(ROJO));
            } else if !msg.is_empty() {
                ui.label(msg);
            }
            if let Some(a) = &self.aviso {
                ui.label(RichText::new(a).color(ROJO).small());
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let seguro = self.ajustes.modo_seguro;
                let a = self.ajustes.activo;
                ui.add_enabled_ui(!corriendo, |ui| {
                    let p = &mut self.ajustes.perfiles[a];

                    // 1. Intervalo de clic
                    marco(ui, "Intervalo de clic", |ui| {
                        let (mut h, mut m, mut s, mut ms) = partir(p.intervalo_ms);
                        let mut toco = false;
                        ui.horizontal(|ui| {
                            for (valor, nombre, max) in [(&mut h, "Horas", 23), (&mut m, "Minutos", 59), (&mut s, "Segundos", 59), (&mut ms, "Milisegundos", 999)] {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(nombre).small());
                                    toco |= ui.add(egui::DragValue::new(valor).range(0..=max)).changed();
                                });
                            }
                        });
                        if toco {
                            p.intervalo_ms = juntar(h, m, s, ms).max(perfil::INTERVALO_MINIMO_MS);
                            cambio = true;
                        }
                    });
                    ui.add_space(6.0);

                    // 2. Opciones: botón, tipo de clic y modo del atajo
                    marco(ui, "Opciones", |ui| {
                        egui::Grid::new("opciones").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                            ui.label("Botón del ratón");
                            egui::ComboBox::from_id_salt("boton").selected_text(p.boton.nombre()).show_ui(ui, |ui| {
                                for b in Boton::TODOS {
                                    cambio |= ui.selectable_value(&mut p.boton, b, b.nombre()).changed();
                                }
                            });
                            ui.end_row();
                            ui.label("Tipo de clic");
                            egui::ComboBox::from_id_salt("tipo").selected_text(if p.doble { "Doble" } else { "Sencillo" }).show_ui(ui, |ui| {
                                cambio |= ui.selectable_value(&mut p.doble, false, "Sencillo").changed();
                                cambio |= ui.selectable_value(&mut p.doble, true, "Doble").changed();
                            });
                            ui.end_row();
                        });
                    });
                    ui.add_space(6.0);

                    // 3. Más opciones: casillas como en XClicker
                    marco(ui, "Más opciones", |ui| {
                        ui.horizontal(|ui| {
                            let mut repetir = p.repeticiones != 0;
                            if ui.checkbox(&mut repetir, "Repetir").changed() {
                                p.repeticiones = if repetir { 10 } else if seguro { LIMITE_SEGURO } else { 0 };
                                cambio = true;
                            }
                            ui.add_enabled_ui(repetir, |ui| {
                                let max = if seguro { LIMITE_SEGURO } else { 10_000_000 };
                                cambio |= ui.add(egui::DragValue::new(&mut p.repeticiones).range(1..=max).suffix(" veces")).changed();
                            });
                            if !repetir {
                                ui.label(RichText::new("hasta que lo pares").weak());
                            }
                        });
                        ui.horizontal(|ui| {
                            let mut propia = p.donde == Donde::Fijo;
                            if ui.checkbox(&mut propia, "Posición personalizada").changed() {
                                p.donde = if propia { Donde::Fijo } else { Donde::Actual };
                                cambio = true;
                            }
                            ui.add_enabled_ui(propia, |ui| {
                                cambio |= ui.add(egui::DragValue::new(&mut p.fijo_x).prefix("X ")).changed();
                                cambio |= ui.add(egui::DragValue::new(&mut p.fijo_y).prefix("Y ")).changed();
                                if ui.button("Obtener").on_hover_text("Pon el ratón donde quieras: se lee en 3 s").clicked() {
                                    std::thread::sleep(Duration::from_secs(3));
                                    if let Some((x, y)) = motor::posicion_cursor() {
                                        p.fijo_x = x;
                                        p.fijo_y = y;
                                        cambio = true;
                                    }
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            let mut aleatorio = p.aleatorio_ms > 0;
                            if ui.checkbox(&mut aleatorio, "Intervalo aleatorio").changed() {
                                p.aleatorio_ms = if aleatorio { (p.intervalo_ms / 5).max(1) } else { 0 };
                                cambio = true;
                            }
                            ui.add_enabled_ui(aleatorio, |ui| {
                                cambio |= ui.add(egui::DragValue::new(&mut p.aleatorio_ms).range(0..=10_000).prefix("± ").suffix(" ms")).changed();
                            });
                        });
                        ui.horizontal(|ui| {
                            let mut mantener = p.mantener_ms > 0;
                            if ui.checkbox(&mut mantener, "Mantener pulsado").changed() {
                                p.mantener_ms = if mantener { 100 } else { 0 };
                                cambio = true;
                            }
                            ui.add_enabled_ui(mantener, |ui| {
                                cambio |= ui.add(egui::DragValue::new(&mut p.mantener_ms).range(1..=60_000).suffix(" ms")).changed();
                            });
                        });
                    });
                });
                ui.add_space(6.0);

                // 4. Lo que XClicker no tiene: perfiles y secuencia
                egui::CollapsingHeader::new("Perfiles y secuencia").default_open(false).show(ui, |ui| {
                    ui.add_enabled_ui(!corriendo, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Perfil:");
                            let actual = self.ajustes.perfil().nombre.clone();
                            egui::ComboBox::from_id_salt("perfil").selected_text(actual).show_ui(ui, |ui| {
                                for (i, p) in self.ajustes.perfiles.iter().enumerate() {
                                    if ui.selectable_label(i == self.ajustes.activo, &p.nombre).clicked() {
                                        self.ajustes.activo = i;
                                        cambio = true;
                                    }
                                }
                            });
                            if ui.button("Borrar").clicked() && self.ajustes.perfiles.len() > 1 {
                                self.ajustes.perfiles.remove(self.ajustes.activo);
                                self.ajustes.activo = 0;
                                cambio = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.nombre_nuevo).hint_text("Nombre del perfil nuevo").desired_width(200.0));
                            if ui.button("Guardar como nuevo").clicked() && !self.nombre_nuevo.trim().is_empty() {
                                let mut p: Perfil = self.ajustes.perfil().clone();
                                p.nombre = self.nombre_nuevo.trim().to_string();
                                self.ajustes.perfiles.push(p);
                                self.ajustes.activo = self.ajustes.perfiles.len() - 1;
                                self.nombre_nuevo.clear();
                                cambio = true;
                            }
                        });
                        let a = self.ajustes.activo;
                        let p = &mut self.ajustes.perfiles[a];
                        ui.separator();
                        let mut secuencia = p.donde == Donde::Secuencia;
                        if ui.checkbox(&mut secuencia, "Usar secuencia (en vez de un solo punto)").changed() {
                            p.donde = if secuencia { Donde::Secuencia } else { Donde::Actual };
                            cambio = true;
                        }
                        ui.label(RichText::new("Para grabar un paso: pon el ratón encima y pulsa Mayús + F10.").small());
                        let mut quitar = None;
                        for (i, paso) in p.pasos.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!("{}.", i + 1));
                                cambio |= ui.add(egui::DragValue::new(&mut paso.x).prefix("X ")).changed();
                                cambio |= ui.add(egui::DragValue::new(&mut paso.y).prefix("Y ")).changed();
                                egui::ComboBox::from_id_salt(("boton", i)).selected_text(paso.boton.nombre()).width(90.0).show_ui(ui, |ui| {
                                    for b in Boton::TODOS {
                                        cambio |= ui.selectable_value(&mut paso.boton, b, b.nombre()).changed();
                                    }
                                });
                                cambio |= ui.add(egui::DragValue::new(&mut paso.espera_ms).range(perfil::INTERVALO_MINIMO_MS..=600_000).suffix(" ms")).changed();
                                if ui.button("✕").clicked() {
                                    quitar = Some(i);
                                }
                            });
                        }
                        if let Some(i) = quitar {
                            p.pasos.remove(i);
                            cambio = true;
                        }
                        if !p.pasos.is_empty() && ui.button("Vaciar secuencia").clicked() {
                            p.pasos.clear();
                            cambio = true;
                        }
                    });
                });
            });
        });

        // Ajustes (como el diálogo de XClicker)
        if self.ver_ajustes {
            let mut abierto = true;
            egui::Window::new("Ajustes").open(&mut abierto).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.add_enabled_ui(!corriendo, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Modo del atajo");
                        egui::ComboBox::from_id_salt("modo_atajo")
                            .selected_text(match self.ajustes.modo_atajo { ModoAtajo::Normal => "Normal (pulsar para empezar/parar)", ModoAtajo::Mantener => "Mantener (clica mientras lo mantienes)" })
                            .show_ui(ui, |ui| {
                                cambio |= ui.selectable_value(&mut self.ajustes.modo_atajo, ModoAtajo::Normal, "Normal (pulsar para empezar/parar)").changed();
                                cambio |= ui.selectable_value(&mut self.ajustes.modo_atajo, ModoAtajo::Mantener, "Mantener (clica mientras lo mantienes)").changed();
                            });
                    });
                    cambio |= ui.checkbox(&mut self.ajustes.modo_seguro, "Modo seguro (máximo 1000 clics, nunca sin límite)").changed();
                    ui.horizontal(|ui| {
                        ui.label("Espera antes de empezar");
                        cambio |= ui.add(egui::DragValue::new(&mut self.ajustes.cuenta_atras_ms).range(300..=10_000).suffix(" ms")).changed();
                    });
                    ui.label(RichText::new("La tecla del atajo (F10) se cambia en ~/.config/hypr/mis-ajustes.lua.").small().weak());
                    ui.label(RichText::new("No lo uses en juegos en línea ni en apps que prohíban automatizar.").small().weak());
                });
            });
            self.ver_ajustes = abierto;
        }

        if cambio {
            self.cambios = true;
            self.guardado = Instant::now();
        }
        self.guardar_si_toca();
        ctx.request_repaint_after(Duration::from_millis(if corriendo { 100 } else { 400 }));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        motor::parar(&self.estado);
        self.ajustes.sanear();
        let _ = perfil::guardar_en(&perfil::ruta(), &self.ajustes);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn partir_y_juntar_el_intervalo() {
        assert_eq!(partir(3_723_456), (1, 2, 3, 456));
        assert_eq!(juntar(1, 2, 3, 456), 3_723_456);
        assert_eq!(partir(150), (0, 0, 0, 150));
    }
}
