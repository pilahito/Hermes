# Hermes

Autoclicker propio en Rust para Linux (Hyprland, Wayland y X11), en español, con la misma distribución que XClicker.

- Intervalo en horas, minutos, segundos y milisegundos, con variación aleatoria opcional.
- Botón izquierdo, derecho o central; clic sencillo o doble; mantener pulsado.
- Repetir N veces o hasta que lo pares; posición personalizada (punto fijo).
- Perfiles guardados y secuencias grabadas (varios puntos, cada uno con su botón y su espera).
- Modo seguro activado por defecto (máximo 1000 clics, nunca sin límite).
- Ratón virtual propio por `uinput` (`hermes-raton`): no necesita XWayland ni `ydotool`.

## Uso

```
hermes            # abre la ventana
hermes alternar   # empieza o para (para un atajo)
hermes pulsar     # empieza (modo «mantener»: al pulsar el atajo)
hermes soltar     # para   (modo «mantener»: al soltar el atajo)
hermes parar
hermes punto      # añade la posición del ratón como paso de la secuencia
hermes estado
```

Los ajustes se guardan en `~/.config/hermes/perfiles.json`. Si ese archivo se estropea, se aparta como `perfiles.json.roto` en vez de perderse.

### Hyprland (configuración Lua)

```lua
-- sin aceleración en el ratón virtual, para que los puntos fijos sean exactos
hl.device({ name = "hermes-raton", accel_profile = "flat", sensitivity = 0 })
hl.bind("F10", hl.dsp.exec_cmd("hermes alternar"))
hl.bind("SHIFT + F10", hl.dsp.exec_cmd("hermes punto"))
```

Tu usuario tiene que poder escribir en `/dev/uinput`.

## Compilar

```
cargo build --release
```

No lo uses en juegos en línea ni en aplicaciones que prohíban la automatización.

Licencia MIT.
