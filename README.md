# ~ (gpui-notes)

App de notas con ventana nativa, modo oscuro y estilo TUI, hecha con
[GPUI](https://www.gpui.rs) (el framework de Zed) a través de `gpui-kit`.

## Estructura (importante)

```
gpui-notes\
├── Cargo.toml
├── Cargo.lock        <- déjalo: fija las versiones, GPUI cambia seguido
├── assets\           <- fuente JetBrains Mono (se incluye dentro del .exe)
│   ├── JetBrainsMono-Regular.ttf
│   ├── JetBrainsMono-Bold.ttf
│   └── OFL.txt
└── src\
    └── main.rs
```

## Requisitos en Windows

- Rust estable reciente (`rustup update`)
- Build Tools de Visual Studio con **Desarrollo para el escritorio con C++**
  (incluye el SDK de Windows; GPUI usa `fxc.exe` de ahí para compilar shaders)

## Ejecutar

```powershell
cargo run --release
```

La primera compilación tarda varios minutos (muchas dependencias).

## Atajos

| Tecla | Acción |
|---|---|
| `Ctrl+N` (`Cmd+N` en macOS) | Nueva nota |
| `Ctrl+F` (`Cmd+F` en macOS) | Ir al buscador |

Todo lo demás es con el mouse. Los cambios se guardan solos mientras escribes.

## Datos

Usa el mismo archivo que la versión TUI (`tui-notes/notes.json` en el directorio de datos
del sistema), así que ambas apps comparten las notas.

## Licencias

La fuente JetBrains Mono se distribuye bajo SIL Open Font License 1.1 (ver `assets/OFL.txt`).
