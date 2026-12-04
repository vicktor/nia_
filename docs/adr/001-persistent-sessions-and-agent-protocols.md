# Persistent sessions and agent integration / Sesiones persistentes y agentes

Date / Fecha: 2026-12-04. Status / Estado: implemented; isolated validation passed;
included in v0.8.18 for testing; native visual acceptance pending.

## Problem / Problema

The macOS application currently owns local PTYs. Closing it ends the processes;
replaying history and restarting an agent is different from reconnecting to a
running session. A process activity flag cannot distinguish an agent working
from an agent waiting for approval. Terminal compatibility fixes currently live
in local patches to vt100/vte.

La aplicación posee las PTY locales: cerrar la interfaz termina los procesos.
Queremos conservarlos al cerrar y volver a conectar, distinguir estados de los
agentes y evaluar un motor VT con mayor compatibilidad.

## Decisions / Decisiones

1. A bundled local session service owns the existing Rust core, PTYs, parsers,
   metadata and persistence. The native application uses a private Unix socket.
   No network listener, remote execution service or new cloud dependency.
   One writer per session; disconnect releases ownership without closing PTYs.
   Explicit session termination still closes its process. Machine restart does
   not preserve process memory. Existing SSH/tmux and encrypted Sync remain.
2. Implement bounded OSC 7501 program-status reports, capability queries, and
   lifecycle cleanup. Use reported states when present, preserving process
   activity as a fallback. Evaluate authenticated OSC 7577 resume reports against
   the existing allowlist; never execute arbitrary terminal output.
3. Evaluate the stable libghostty-vt C API using the official 1.0.2 XCFramework,
   pinned download checksum and synthetic compatibility fixtures. Keep the
   current parser as the shipping engine until snapshot, history, input, resize
   and restoration parity are verified. Preserve SwiftUI/AppKit/Metal.

El servicio será local y privado, con reconexión y control exclusivo por sesión.
Los protocolos de agentes tendrán límites de tamaño y validación. La evaluación
de libghostty será reproducible y no cambiará el motor predeterminado sin probar
la equivalencia de las funciones que ya utiliza nia_.

## Validation / Validación

- Real isolated service with two terminals: retain process IDs and in-memory
  shell state across client disconnect/restart, output while disconnected,
  resizing, explicit close and contention between clients.
- Fragmented OSC reports, malformed payloads, limits, lifecycle, authentication
  failures and compatibility with ordinary terminal output.
- Native compilation and existing regression suites; no restarting installed
  nia_ or using personal terminal histories as test fixtures.

Results on macOS arm64 / Resultados:

- 113 Rust tests; 5 service integration tests with real PTYs, including detached
  startup and the C ABI; 41 C exports checked against the bridge declarations.
- 23 Swift geometry checks; 5 build-preflight tests; 6 libghostty probe groups.
- Signed native candidate: `dist/nia-service-candidate.app`. The existing CMake
  cache referenced a removed Homebrew OpenSSL version; regenerating its OpenSSL
  entries fixed the build without source changes to the inference engine.
- Manual focus/scroll/agy acceptance remains pending. Installed nia_ and its live
  sessions were not replaced, closed or used as fixtures. Release v0.8.18 is intended for user acceptance testing.

## Sources / Fuentes

- https://www.superlogical.com/rex/docs/build/program-status
- https://www.superlogical.com/rex/docs/build/program-resume
- https://lib.ghostty.org/vt/installing.html
