# libghostty-vt evaluation / Evaluación

2026-12-04, macOS arm64, official libghostty-vt **1.0.2** XCFramework.

Run / Ejecutar:

```sh
bash scripts/probe-ghostty-vt.sh
```

The script downloads about 15 MiB on its first run, checks a pinned SHA-256,
extracts under `.build/ghostty-evaluation`, compiles a C client and runs it.
It does not change the app, install libraries globally or touch saved sessions.
The dependency is an evaluation artifact and is not included in releases.

El script descarga unos 15 MiB la primera vez, verifica SHA-256 y ejecuta una
prueba en C dentro de `.build/ghostty-evaluation`. No modifica la aplicación,
instala bibliotecas globales ni accede a sesiones personales.

## Results / Resultados

Six groups passed on arm64:

- CBT with default/explicit counts; DECAWM margin overwrite and re-enabling wrap.
- Accents, emoji and CJK split at every UTF-8 byte boundary.
- Column resize with reflow, preserving a soft-wrapped line.
- Styled VT export and exact formatted round-trip through a fresh terminal.
- Primary screen content after entering and leaving the alternate screen.
- An independent render snapshot remains readable after freeing its terminal.

Pasaron seis grupos de comprobaciones: movimientos de cursor, UTF-8 fragmentado,
redistribución de texto al cambiar de tamaño, formato ANSI, pantalla alternativa
y una copia del estado de dibujo independiente del terminal.

These are synthetic compatibility checks, not a live `agy` acceptance test,
a throughput benchmark, an Intel run or proof of full parity with nia_.
Son pruebas sintéticas; no validan por sí solas una sesión real de `agy`, el
rendimiento, Intel ni la equivalencia completa con nia_.

## Decision / Decisión

The stable C API is viable without replacing SwiftUI/AppKit/Metal. Keep the
shipping parser until a separate backend can pass nia_'s existing regression
suites. The next implementation must cover:

1. `NIA1` cell, color, cursor and revision snapshots, including wide/combining
   characters, selection, links, fonts and accessibility.
2. Bounded history, frozen reading view, command anchors and large disk replay.
3. Resize/scroll anchors, mouse reporting, keyboard modes and synchronized output.
4. PTY query callbacks, OSC status/resume and process restoration without replaying
   historical side effects.
5. Apple Silicon and Intel builds, memory/latency measurements against the current
   engine, license packaging and real Codex/Claude/agy smoke tests.

La API C permite conservar nuestra interfaz y Metal. No se cambia todavía el
motor publicado: falta implementar y probar el adaptador de celdas, historial,
entrada, redimensionado y recuperación, además de medirlo en ambas arquitecturas.

Official installation and release details:
[libghostty-vt](https://lib.ghostty.org/vt/installing.html).
Ghostty is MIT licensed; this nia_ probe is MPL-2.0.
