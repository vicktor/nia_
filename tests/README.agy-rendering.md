# Antigravity rendering regression / Regresión de renderizado de Antigravity

## Automated / Automatizado

```sh
cargo test --locked --lib agy_
cargo test --locked --test terminal_tabs --test terminal_utf8
```

The tests cover backward tab stops, pending wrap, disabled automatic wrapping,
wide characters, UTF-8 packet boundaries, live core snapshots, scrollback and
raw-log restoration. Fixtures use synthetic text only.

Las pruebas cubren tabulaciones inversas, saltos pendientes, salto automático
desactivado, caracteres anchos, UTF-8 repartido entre paquetes, capturas del
motor en directo, scroll y restauración del registro. Solo usan texto sintético.

## Manual reproduction / Reproducción manual

1. Open a new nia_ terminal in an empty scratch directory, about 80 columns wide.
   / Abre un terminal nuevo de nia_ en una carpeta temporal vacía, de unas 80 columnas.
2. Run `agy --sandbox --mode plan` and request the following, without tools:
   / Ejecuta `agy --sandbox --mode plan` y solicita lo siguiente, sin herramientas:

   > No uses herramientas, no leas archivos ni ejecutes comandos. Escribe 60
   > líneas numeradas del 01 al 60. Cada línea debe decir: Texto de prueba
   > abcdefghijklmnopqrstuvwxyz áéíóú 漢字 ✅. No añadas nada más.

3. Check cursor alignment while output streams, then scroll through the response.
   Text must not jump horizontally, overwrite adjacent lines or lose spaces.
   / Comprueba el cursor durante la respuesta y recórrela con scroll. El texto
   no debe saltar horizontalmente, sobrescribir otras líneas ni perder espacios.
4. Repeat in two split panes, interrupt the synthetic sessions, then restart nia_.
   Inspect both histories independently and repeat at a narrower pane width.
   / Repite en dos paneles divididos, interrumpe las sesiones de prueba y reinicia
   nia_. Comprueba ambos historiales y repite con paneles más estrechos.

## Validation evidence / Evidencia de validación

With agy 1.5.22, a 30×80 PTY response was captured in 955 packets. Replaying
those same boundaries through the patched parser and xterm.js headless 6.0.0
with Unicode 11 produced identical visible rows, cursor coordinates and retained
history at all 955 checkpoints (55 history rows at the end). This checks parser
state; it is not a visual test of the running Metal renderer. The raw capture is
kept outside the repository because agy's startup can include account details.

Con agy 1.5.22 se capturó una respuesta en una PTY de 30×80 en 955 paquetes.
El parser corregido y xterm.js headless 6.0.0 con Unicode 11 coinciden en texto,
cursor e historial en los 955 puntos (55 filas finales de historial). Esta
comparación verifica el parser; no es una prueba visual del renderizador Metal.
La captura no se incorpora al repositorio porque el inicio de agy puede mostrar
datos de la cuenta.

The full Rust suite passes (102 tests), as do the five build-environment tests.
The native bundle builds and passes strict signature verification. The repository
still has pre-existing formatting differences outside this patch.

Pasan las 102 pruebas de Rust y las cinco del entorno de compilación. La aplicación
nativa compila y supera la verificación estricta de firma. El repositorio conserva
diferencias previas de formato ajenas a este parche.
