# Local session service / Servicio local de sesiones

The bundled `nia-session-service` owns local PTYs, VT state and persistence.
The app starts it on demand and connects through a same-user Unix socket.
Closing the UI detaches; reopening attaches to the **same running processes**.
No launch agent, account, port, `tmux` installation or network service is needed.

El ayudante incluido `nia-session-service` mantiene las PTY, el estado del terminal
y el guardado. Se inicia bajo demanda y usa un socket privado del usuario. Cerrar
nia_ desconecta la interfaz; volver a abrirla recupera **los mismos procesos**.
No requiere cuentas, puertos, un agente de inicio ni instalar `tmux`.

## Lifetime and ownership / Duración y control

- A session has one writer across windows and app instances. Closing its window
  releases ownership; it remains available to another instance. Removing a tab
  still remembers its removal and never restores it automatically.
- Explicitly terminating a session closes its PTY and discards agent recovery.
  A process that exits normally stays exited. The idle service exits after one
  minute with no PTYs and no clients.
- Reboot, logout or killing the service ends local processes. Disk history and
  validated agent recovery still apply; process RAM is not restored.
- Existing SSH/tmux tabs and encrypted Drive/iCloud Sync retain their behavior.
  Sync transfers saved session data, not this service, its socket, live processes
  or OSC resume records between machines.
- Running sessions keep the service version that created them through app
  updates. A replacement service starts after the old one exits; updates never
  kill live work to replace it. The first upgrade from an app without this helper
  cannot transfer that old app's live PTYs into the new service.
- Development executables without an adjacent helper retain the embedded core.
  `NIA_DATA_DIR` is an absolute-path override for isolated tests; production keeps
  the legacy `ember-terminal` data directory and `dev.nia.terminal` bundle id.

Cada sesión tiene un único escritor entre todas las ventanas e instancias. Al
cerrar su ventana se libera el control sin matar el proceso. Retirar una pestaña
sigue impidiendo que reaparezca automáticamente. Terminar una sesión sí cierra
su PTY y elimina su recuperación pendiente. El servicio sale tras un minuto sin
sesiones ni clientes. Un reinicio de macOS termina los procesos; se conserva el
historial guardado, no la RAM. Drive/iCloud no trasladan procesos vivos ni estos
registros OSC. Las actualizaciones mantienen el servicio que ya está trabajando
hasta que pueda salir; la primera migración no captura las PTY de versiones
anteriores que aún estén abiertas.

## Program protocols / Protocolos de programas

OSC 7501 supplies explicit idle/working/blocked/done/error states. A per-session
bounded streaming parser accepts fragmented reports and capability queries.
The color control shows a waiting, completed or error symbol and a tooltip with
plain text and optional progress. Working reports pulse; an explicit idle report
stays still. Without reports, the existing process-activity indicator applies.
Prompt marks clear transient states; typing acknowledges completed/error states.
No system notification or keyboard focus change is triggered.

OSC 7577 supports a deliberately narrow set of recovery commands: Claude, Codex,
agy and Gemini with an explicit stable conversation ID, matching the existing
resume allowlist. It requires a fresh random per-PTY `OSC7577_TOKEN`, valid SHA-256,
a timestamp within 60 seconds and a live same-user owner in that PTY's process
tree. PID birth time prevents reuse. The local record is stored atomically with
0600 permissions, removed after owner exit, and consumed before replay. Root and
dedicated remote sessions do not advertise this feature. Recorded output never
produces status queries or resume actions during history restoration.

OSC 7501 permite mostrar actividad, espera, fin o error comunicados por el propio
programa. Los detalles aparecen al pasar el puntero por su indicador. Sin estos
mensajes se mantiene la detección actual de procesos. No se mueve el foco ni se
generan notificaciones del sistema.

OSC 7577 acepta únicamente las formas conocidas de recuperación de Claude,
Codex, agy y Gemini con ID explícito. Valida una clave distinta por terminal,
firma SHA-256, hora, usuario, árbol de procesos, PTY y nacimiento del PID. Guarda
el registro local con permisos 0600 y lo consume antes de volver a ejecutar.
No acepta informes desde SSH dedicado o como root ni reproduce acciones al leer
historial. **Esto no descubre automáticamente el ID de clientes que no emiten el
protocolo.** No se modifica la configuración de los agentes.

For example, a program can report completion:

```sh
printf '\033]7501;state=done:app=build:msg=T0s=\007'
```

Protocols: [status](https://www.superlogical.com/rex/docs/build/program-status),
[resume](https://www.superlogical.com/rex/docs/build/program-resume).

## Reproduction / Comprobación

```sh
cargo build --lib --bin nia-session-service
python3 -m unittest discover -s tests -p test_session_service.py -v
cargo test --locked --all-targets
./scripts/build-native-macos.sh "$PWD/dist/nia-service-candidate.app"
```

Automated tests use a unique data directory and real PTYs. They cover two
sessions retaining PIDs, in-memory variables, offline output and colors across
client restart; resize; ownership transfer and rejection; dismissal; explicit
termination; malformed frames; duplicate service startup; authenticated resume
after service loss; and the actual C ABI used by Swift.

Manual acceptance on disposable sessions: open two split terminals, start a
counter in one, change an unexported variable in the other, quit/reopen the
candidate and verify both. Confirm that selection, scrollback, focus, window
closing and multiple app instances remain usable. Do not mix the candidate with
an older installed app against the same live data directory during migration.
