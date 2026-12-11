<p align="center">
  <img src="assets/nia-icon.png" alt="nia_ icon" width="144" />
</p>

# nia_

**Tu terminal. Tu memoria. En todas partes.**

[English](README.md) · [Código / GitHub](https://github.com/vicktor/nia_) · [Licencia (MPL-2.0)](LICENSE) · [Cómo contribuir](CONTRIBUTING.md)

nia_ es un **terminal experimental nativo para macOS** que combina una interfaz SwiftUI/AppKit, renderizado Metal y un núcleo Rust para PTY, sesiones e historial. Está pensado para desarrolladores que buscan sesiones persistentes con nombre, una interfaz ligera y asistencia de IA opcional.

> **Versión de desarrollo, no completamente estabilizada.** Remote, el reflow ANSI y la recuperación de historiales siguen sujetos a pruebas. Haz backup antes de actualizar. No se afirma que la seguridad esté auditada ni se prometen consumos de memoria verificados.

## Idiomas y confirmación de salida (v0.7.1)

- nia_ está localizada en **inglés y español**, incluidos menús, Preferencias, IA, estados del modelo, errores y acciones contextuales.
- Entra en **Preferencias → General → Idioma** para elegir **Automático (macOS)**, **English** o **Español**. La elección queda guardada sin cambiar identificadores ni historiales.
- **Preguntar antes de cerrar una sesión con exit** está activado por defecto. Si escribes exactamente `exit` o `logout` en una shell Zsh local e interactiva, nia_ pide permiso **antes de ejecutar el comando**.
- Cancelar conserva la shell. Confirmar permite el exit y retira la pestaña cuando la PTY ha terminado y su salida se ha guardado; el historial permanece disponible para abrirla de nuevo.
- Si un programa termina por sí solo, nia_ no puede impedir su finalización, pero retira la pestaña local una vez guardada la salida.
- La confirmación previa de `exit` se aplica por ahora solo a **Zsh local**, no a Bash, Fish, SSH remoto ni comandos de salida internos de otras aplicaciones.

## Espacios de trabajo multiventana (experimental)

- **⌘N** (Archivo → Nueva ventana) abre otra ventana nativa de nia_.
- Cada ventana tiene pestañas ordenadas, split, foco y distribución independientes.
- Las sesiones locales muestran el `favicon.*` del proyecto (también `favicon-*.png`, etc.) si existe en su carpeta de trabajo o hasta dos niveles de subcarpetas. Se excluyen la carpeta personal y carpetas generales como Documents/Downloads. La búsqueda y la decodificación de miniaturas se ejecutan en una cola de fondo limitada, con presupuesto de tiempo/entradas y caché de resultados y ausencias; se omiten carpetas ocultas, dependencias, compilaciones, enlaces simbólicos, volúmenes de red y archivos solo disponibles en la nube. Se admiten PNG, ICO, SVG autocontenidos y formatos de imagen habituales. El icono sigue los cambios de directorio; las sesiones remotas o sin icono conservan el símbolo normal. No se modifican los iconos de Finder.
- Al mover o redimensionar una ventana se guardan su posición y tamaño en este Mac. Al abrirla se recuperan esos datos; si macOS crea una escena nueva, se usa la última posición guardada. Si se desconecta un monitor, la ventana se ajusta a una pantalla disponible. Entrar o salir de pantalla completa conserva las dimensiones de la ventana normal.
- Todas las ventanas del mismo proceso de la aplicación comparten un único motor Rust/PTY; cerrar una pestaña no elimina su historial.
- Al retirar una pestaña, se recuerda el cierre tras reiniciar, incluso si macOS genera otro identificador de ventana. No vuelve a restaurarse automáticamente hasta que la abras expresamente desde las sesiones guardadas. Cerrar una ventana o salir de la app sigue conservando sus demás pestañas para restaurarlas.
- Usa el botón de carpeta con «+» para recuperar sesiones guardadas.
- Una sesión solo se puede editar en una ventana a la vez para evitar conflictos de tamaño PTY.
- Las distribuciones se guardan en SQLite y se incluyen en los backups cifrados.
- La distribución anterior se migra una sola vez y las nuevas ventanas empiezan vacías.
- La restauración de todas las ventanas tras cerrar nia_ todavía depende del sistema de escenas de macOS.

El servicio local incluido también coordina instancias distintas de la app. Cada sesión tiene un único escritor. Cerrar una ventana libera sus sesiones sin terminar los procesos; salir y volver a abrir nia_ permite reconectarse a ellos. Reiniciar el Mac sí termina los procesos locales. [Funcionamiento, límites y pruebas](docs/session-service.md).

## Actualizaciones, fuentes y consumo de IA

- La ventana de actualización es más ancha y reserva espacio para ver al menos diez líneas de novedades, con desplazamiento para las descripciones más largas.
- Los indicadores de consumo se muestran sin la cápsula de cristal en macOS 26+, con un separador vertical antes de los botones de la barra. El separador desaparece cuando no hay ningún proveedor visible.
- **nia_ → Buscar actualizaciones…** consulta las releases de `vicktor/nia_`. En **Preferencias → Actualizaciones** puedes activar la búsqueda diaria y elegir **Estables y preliminares** (predeterminado) o **Solo estables**. Nunca ofrece una versión anterior a la instalada.
- Primero consulta GitHub sin autenticación. Mientras el repositorio sea privado, nia_ puede usar la sesión existente de GitHub CLI (`gh`) para consultar y descargar releases. Esta alternativa se puede desactivar y nunca copia el token a nia_. Cuando el repositorio sea público, las actualizaciones funcionarán sin `gh` automáticamente.
- Primero se descarga el ZIP de tu arquitectura y se verifican su SHA-256, el identificador, la versión, la compatibilidad con macOS y la firma del bundle. **Instalar y reiniciar…** pide confirmación. Las sesiones del servicio incluido siguen vivas; actualizar desde una versión anterior sin ese servicio sí termina las PTY locales de la app antigua. Guarda historiales y distribuciones, espera a que cierre esta instancia con todas sus ventanas y sustituye la app. Conserva la versión anterior hasta el arranque de la nueva y la recupera si Launch Services rechaza la apertura. No cierra otras instancias por la fuerza. Si la carpeta no permite escritura, ofrece el enlace a la instalación manual. Las releases actuales tienen firma ad hoc; esto no añade notarización de Apple.
- **Preferencias → Fuentes** permite descargar y usar **JetBrains Mono**, **Fira Code**, **Cascadia Code**, **IBM Plex Mono** y **Source Code Pro**. Los archivos proceden de una revisión fijada del repositorio oficial de Google Fonts, incluyen la licencia OFL y se comprueban contra un SHA-256 incluido en el catálogo. Se registran solo para nia_; no se instalan globalmente. El terminal dibuja por celdas y no activa ligaduras entre caracteres.
- **Preferencias → IA → Consumo de Claude y Codex** activa una barra opcional de cuota semanal utilizada. Al pulsarla se muestran también las ventanas de cuota disponibles, su reinicio y los tokens con su ámbito indicado. Los datos ausentes o caducados no se convierten en cero.
- **Codex** utiliza su CLI local y los métodos de consulta de cuenta de `app-server`, cada cinco minutos. No inicia conversaciones ni genera tokens. Puedes seleccionar el ejecutable si no se detecta. El total de tokens, cuando existe, es acumulado de la cuenta y no representa el límite semanal.
- **Claude** consulta su CLI local cada cinco minutos mediante `get_usage`, la misma fuente que `/usage`. La barra muestra la cuota semanal general; los límites por modelo, como Fable, aparecen por separado al pulsarla. No se envían mensajes al modelo, se desactivan herramientas y personalizaciones y no se guarda ninguna conversación. Requiere una versión reciente de Claude Code con sesión iniciada; puedes seleccionar el ejecutable en Preferencias si no se detecta. Si la consulta falla, conserva la lectura anterior con un aviso, sin sustituirla por porcentajes contradictorios de la línea de estado.
- **Conectar tokens de sesión** es opcional: añade un adaptador a `statusLine` y conserva el comando anterior. Reinicia las sesiones de Claude abiertas para aplicarlo. Solo aporta el total de tokens de la última sesión que entregó datos y nunca sustituye las cuotas de la cuenta. **Desconectar tokens de sesión** restaura la línea anterior, siempre que no la hayas cambiado después. No se leen conversaciones ni se copian credenciales; solo se guardan métricas numéricas. Una configuración de proyecto que sustituya `statusLine` puede impedir la lectura de tokens de sesión.


## Actividad de las sesiones

Los programas que emiten OSC 7501 pueden indicar que están trabajando, esperando
respuesta, han terminado o han fallado, con un mensaje y progreso opcional en la
ayuda del indicador. Los informes autenticados OSC 7577 permiten guardar el ID
de una conversación compatible para recuperarla localmente. Los clientes que no
emiten esos mensajes mantienen el comportamiento anterior: esto no descubre sus
ID automáticamente. [Protocolos y límites](docs/session-service.md).

El punto de color de la sesión pulsa suavemente mientras hay un comando, agente
o trabajo en segundo plano, aunque no produzca salida. Los trabajos suspendidos
también mantienen el indicador activo. Se detiene al quedar la shell en reposo
sin trabajos. El estado se actualiza dos veces por segundo en todas las pestañas,
incluidas las no seleccionadas; escribir en el prompt sin ejecutar no lo activa.
Con **Reducir movimiento** de macOS, la actividad se indica con un aro fijo.
Al pasar el puntero por el punto se muestra su estado; pulsarlo sigue cambiando
el color de la sesión.

Una conexión SSH abierta se muestra activa porque nia_ no puede inspeccionar
los procesos remotos. Los ayudantes persistentes de la shell también cuentan como
procesos hijos. Es un indicador visual, no un medidor de CPU ni una confirmación
adicional de cierre.

## Atajos de edición

El terminal interpreta las tabulaciones inversas que Antigravity CLI (`agy`)
utiliza para redibujar la salida y la línea de entrada, conservando la posición
del cursor y los atributos del texto aunque las secuencias lleguen repartidas
entre varios paquetes de la PTY. También respeta cuando agy desactiva
temporalmente el salto automático de línea al llegar al margen derecho.
Los caracteres UTF-8 divididos entre paquetes conservan el texto y los saltos
de línea posteriores, tanto en directo como al consultar el historial.

Cuando un panel de terminal tiene el foco del teclado:

| Atajo | Acción |
| --- | --- |
| ⌥← / ⌥→ | Retroceder / avanzar una palabra |
| ⌘← / ⌘→ | Ir al principio / final de la línea |
| Ctrl+A / Ctrl+E | Alternativas para ir al principio / final de la línea |
| ⌘F | Buscar en el historial retenido del terminal activo |
| ↩ / ⇧↩ en el buscador; ⌘G / ⇧⌘G | Coincidencia siguiente / anterior, volviendo al inicio o al final |
| Esc durante la búsqueda | Cerrar el buscador y devolver el foco al terminal |

Los nuevos atajos con flechas envían las secuencias habituales Meta+B/Meta+F y Ctrl+A/Ctrl+E a la terminal activa sin ejecutar el comando. Funcionan con los atajos Emacs habituales de Zsh y Bash; las aplicaciones interactivas, las shells remotas y los modos Vi o personalizados las interpretan según su propia configuración. Los campos de texto mantienen sus atajos nativos de macOS y se conservan las combinaciones con Option para escribir caracteres.

La búsqueda resalta las coincidencias visibles en amarillo y la seleccionada en naranja, con un contador **posición / total**. Busca texto literal sin distinguir mayúsculas y minúsculas, incluidas palabras partidas por el ancho del terminal y celdas Unicode. Conserva los colores y formatos. Abarca la pantalla actual y el scrollback retenido (las 1.000–100.000 filas configuradas), no el registro completo del disco. El recorrido se realiza en un trabajador cancelable y espera brevemente al escribir. Los resultados usan una captura estable para que la salida nueva no mueva la coincidencia que estás leyendo. El botón de actualizar incluye la salida reciente; cambiar el tamaño actualiza la captura con las nuevas dimensiones. Cada ventana busca en su panel activo. Cerrar el buscador o escribir en el terminal devuelve su vista normal sin ejecutar ningún comando.

Si tras actualizar sigue activo un servicio anterior, el buscador reconstruye la salida ANSI guardada al tamaño actual del terminal y busca en el scrollback configurado. Los procesos siguen ejecutándose. La salida más reciente puede tardar un momento en guardarse y las líneas pueden repartirse de otra forma si cambió el ancho. Usa el botón de actualizar para incluir la salida que se haya guardado desde entonces.

## Enlaces inteligentes (inspirados en iTerm2, sin añadir peso)

En el terminal, haz **⌘+clic** sobre una URL HTTP/HTTPS para abrirla en el navegador predeterminado. También puedes hacer clic derecho en el enlace y elegir **Abrir enlace** o **Copiar enlace**. Las rutas locales usan el mismo gesto: las carpetas se abren en Finder, los HTML en el navegador predeterminado, las imágenes en Vista Previa y los demás documentos en su aplicación predeterminada de macOS. Las aplicaciones y los ejecutables se muestran en Finder. Su menú ofrece **Abrir**, **Mostrar en Finder** y **Copiar ruta**, con el aviso de copia habitual; **Mostrar en Finder** siempre selecciona el elemento sin abrirlo. Se admiten rutas absolutas, `~/…`, relativas (desde la carpeta actual de la sesión), nombres como `README.md`, URLs locales `file://` y referencias `archivo:línea:columna`. Para rutas con espacios, usa comillas, acentos graves o escapa los espacios con `\`. Las sesiones SSH dedicadas mantienen solo los enlaces web; Finder trabaja con archivos locales.

La detección examina únicamente la fila bajo el puntero y no accede al sistema de archivos. Al abrir una ruta, se comprueban su existencia y tipo en una cola de fondo limitada para mantener la respuesta del teclado y el scroll. Si la ruta no existe, suena el aviso estándar del sistema. No se abren URLs con credenciales incrustadas ni esquemas no admitidos. Todavía no se reconocen rutas o URLs partidas entre filas; las rutas relativas de salida antigua usan la carpeta actual de la sesión.

## Corrección de la barra y la restauración de sesiones

- La toolbar nativa de macOS se oculta y se sustituye por dos controles de **28 pt** en la cabecera del terminal (barra lateral y split), evitando los botones gigantes del tema claro.
- Al restaurar una shell local, se inicia con una **pantalla VT limpia**. El historial ANSI renderizado se restaura por encima, conservando colores y atributos sin dejar un prompt antiguo en la pantalla activa.
- La configuración generada de Zsh desactiva el marcador de fin de línea `%` aislado mediante `PROMPT_EOL_MARK=''`. El prompt normal no cambia.

## Historial de comandos (inspirado en iTerm2, ligero)

La barra superior incluye un botón de **Historial de comandos**. Un mismo comando ejecutado varias veces aparece una sola vez, con los datos de la ejecución más reciente y un contador **×N**. La búsqueda conserva fijos el encabezado, el buscador y el pie. Cuando no hay coincidencias muestra **No hay coincidencias**, diferente del estado sin historial.



En las sesiones Zsh locales, nia_ registra los **comandos completados** con fecha de inicio, directorio, duración y código de salida. Abre el historial mediante **⌘⇧H** en la sesión activa o **clic derecho en una sesión → Historial de comandos**. Puedes buscar por comando o directorio, copiar o insertar en la terminal sin ejecutarlo.

- Aprovecha hooks internos `preexec`/`precmd` de Zsh y una tabla SQLite indexada. No hay demonios, modelos ni análisis periódico del texto del terminal.
- Al abrir la vista se consultan los **200 comandos más recientes**; los datos permanecen en SQLite y los backups cifrados tras reiniciar.
- El registro de comandos está disponible por ahora para **Zsh local**. **Ver salida** navega por el texto indexado cuando el comando tiene una marca de navegación.
- Los comandos pueden contener credenciales. Protege la base de datos y las copias.

## Renombrar sesiones y recuperar espacios de trabajo

- Escribe un nombre en **Nueva sesión** y pulsa **Intro** o **+**. El foco del teclado pasa directamente al nuevo terminal, también si ya había otro abierto o estás usando un panel dividido.
- Doble clic sobre el nombre de una sesión en la barra lateral para editarlo. **Intro** guarda; **Escape** cancela. También disponible desde clic derecho → **Renombrar sesión**.
- Los nombres son etiquetas independientes del ID estable guardadas en SQLite. Cambiar el nombre no altera la PTY, los comandos, el scrollback, el tmux remoto ni la distribución guardada.
- Si macOS abre nia_ con un identificador de ventana nuevo, la primera ventana vuelve a recuperar todas las sesiones abiertas anteriormente. Se restauran las shells de todas las pestañas, no solo las visibles.
- Si ejecutas `claude --resume <id>`, `codex resume <id>` o Antigravity con `agy --conversation=<id>`, nia_ recuerda ese identificador mientras está activo y reutiliza el comando al recuperar la shell. Antigravity también admite `--conversation <id>`, `--resume <id>` / `--resume=<id>` y `-r <id>`; se restaura con `agy --conversation=<id>`. Se mantiene la compatibilidad con los comandos de Gemini CLI (`gemini --resume <id>`, `gemini -r <id>` y `gemini --resume=<id>`). Usa un ID estable de sesión; los selectores de última sesión y los índices numéricos de Gemini no se usan para la restauración automática.
- Las pestañas de Zsh local también recuerdan una conexión activa `ssh servidor` o `ssh usuario@servidor` y vuelven a conectarla al recuperar la shell. Se conservan usuario, puerto, rutas de clave/configuración, servidores de salto y las opciones de conexión admitidas, incluidas las comillas y las rutas `~/`. Se utiliza tu configuración y autenticación SSH habitual; no se guardan contraseñas ni el contenido de las claves. Salir de SSH o ejecutar otro comando elimina la reconexión pendiente. Solo se recupera una conexión literal: no se repiten comandos remotos, cadenas de órdenes, redirecciones, variables ni sustituciones. Esto no conserva procesos remotos; para ello están las sesiones dedicadas SSH + tmux. Las pestañas retiradas expresamente de la barra siguen retiradas.
- Para recuperar el agente deben estar instalados su CLI y los datos originales de su conversación. No se pueden identificar retroactivamente las conversaciones iniciadas **antes** de esta funcionalidad.

## Navegación al resultado de comandos (v0.7.4)

Zsh local emite una marca invisible **OSC 133** al iniciar cada comando. El indexador de historial registra en SQLite la línea real correspondiente. Abre el Historial de comandos (⌘⇧H) y pulsa **Ver salida** para saltar a la página del historial sin volver a ejecutar el comando. **Copiar** e **Insertar** siguen igual.

- Sin demonios adicionales ni análisis continuo del renderizado: las marcas se procesan al recibir los bytes ANSI.
- Los comandos anteriores a esta versión no tienen marca; **Ver salida** solo se habilita al ejecutar comandos con los hooks actualizados.
- La navegación usa el scrollback textual indexado: una TUI a pantalla completa no puede reconstruirse píxel a píxel desde texto plano.
- La PTY, Zsh, recuperación de agentes y barra superior no cambian.

## Inicio del terminal, entorno de shell e historial (v0.7.5)

La rejilla inicial de la PTY, de 30 filas × 100 columnas, es provisional. Cada sesión visible recibe ahora las dimensiones reales de su panel, incluso cuando SwiftUI reutiliza la misma vista para otra pestaña sin cambiar el tamaño de la ventana. Solo se recuerda una medida después de que el motor la acepte. La vista también comprueba la rejilla que devuelve el terminal, por lo que una PTY reconectada con el mismo ID no puede conservar un tamaño obsoleto.

- El panel y el terminal ocupan todo el ancho y alto disponible. Se mide después del layout, ignorando vistas sin ventana o de tamaño cero; cambiar la fuente o la escala de pantalla vuelve a validar la rejilla.
- Zsh, Bash y Fish locales arrancan como shells de inicio de sesión interactivas. Zsh carga `.zshenv`, `.zprofile`, `.zshrc` y `.zlogin` con el `ZDOTDIR` que corresponda al usuario, y después instala el historial, los hooks y la restauración del virtualenv de nia_.
- El script de compilación respeta el `cargo` elegido en `PATH`. Si no lo encuentra, comprueba la instalación existente en `${CARGO_HOME:-$HOME/.cargo}/bin`. El mensaje distingue entre una ruta ausente y una instalación de Rust ausente.
- Las shells ya abiertas conservan el entorno con el que arrancaron. Prueba el nuevo entorno en una sesión nueva después de abrir la app actualizada. Compila esta primera actualización desde un terminal en el que ya funcione la herramienta de compilación.

La ruta de **Ver salida** también conserva el texto CRLF, repara los índices derivados antiguos desde los registros originales cuando se necesitan y mantiene una posición absoluta del comando aunque llegue más salida o cambie el tamaño. Los comandos recientes permanecen en la vista de historial aunque su salida quepa en una pantalla.

Consulta [el estado de la beta](STATUS.md) para la validación y los límites de navegación pendientes.

## Escritura y renderizado fluidos

La aplicación nativa utiliza ahora un único reloj de salida con un intervalo objetivo de 1/60 de segundo, en lugar del sondeo de 120 ms por ventana. Los metadatos de sesiones se actualizan por separado cada 500 ms. Los paneles visibles solicitan una captura binaria compacta solo cuando cambia la revisión de su terminal; las listas de sesiones sin cambios no se vuelven a publicar en SwiftUI.

La entrada se escribe en orden fuera del hilo de interfaz, también durante pegados grandes o cuando la PTY está ocupada. Su cola acotada acepta cada evento completo o informa de que todavía no se puede enviar.

Un trabajador en segundo plano guarda la salida original y su índice de texto en orden. El parser de la pantalla ya no espera a sincronizar un archivo en disco para mostrar el eco del teclado. Las colas tienen un límite y frenan la lectura si se llenan, sin descartar salida. La navegación del historial espera a las escrituras pendientes y el cierre normal de la aplicación vacía la cola. La salida puede verse antes de quedar guardada de forma duradera: un cierre forzado o un corte de corriente puede perder el tramo todavía pendiente.

El cursor sigue la fila real del parser, incluidas las filas vacías, y reinicia el parpadeo al escribir o moverse. Los glifos nuevos utilizan una captura inmutable de la textura Metal para que la CPU no sobrescriba una textura que sigue usando un frame anterior.

Consulta [el estado de la beta](STATUS.md) para la validación y las comprobaciones visuales pendientes en macOS. El intervalo de actualización es un objetivo de planificación, no una garantía medida de latencia de extremo a extremo.

## Características

| Área | Funcionalidades actuales | Limitaciones |
| --- | --- | --- |
| Interfaz nativa | Barra lateral SwiftUI, preferencias, menú y apariencia claro/oscuro | macOS 14 o superior |
| Terminal | PTY Rust, interpretación VT, Metal, colores, Unicode, fuente monoespaciada, cursor y opacidad configurables | Reflow y ciertas TUI todavía experimentales |
| Sesiones | Identificadores propios, pestañas ordenables, colores, historial independiente y restauración | Un reinicio de Mac no recupera la RAM de procesos terminados |
| Split | Dos terminales lado a lado o apilados, entrada y PTY independientes, layout recordado | Conviene comprobar restauración tras actualizar |
| Historial | Registro ANSI en disco, índice SQLite, scrollback y paginación | El índice textual no reproduce exactamente pantallas TUI antiguas |
| Entrada | Selección/copia, `⌘C`/`⌘V`, palabra/línea/rectángulo, arrastrar archivos desde Finder, doble Escape | Doble Escape depende de atajos habituales Emacs de la shell |
| IA | Consultas `?` en Zsh local, modelos internos/locales/APIs, propuestas editables y autoejecución restringida | Los modelos pueden equivocarse; la política no es un sandbox |
| Remote | Reconexión SSH + tmux a procesos de otro Mac | No sincroniza automáticamente los workspaces |
| Backup | Snapshots cifrados con restic y restauración por CLI | Hay que configurar y probar la recuperación |

## Requisitos

- macOS 14 o posterior, preferentemente Apple Silicon con Metal.
- Xcode Command Line Tools (`swiftc`, `clang`, `sips` e `iconutil`).
- [Rust](https://rustup.rs/) y Cargo.
- Git y CMake (`brew install cmake`) para compilar el motor opcional `llama-server`. Actualmente el empaquetador nativo lo compila incluso si no utilizas IA Interna.
- Conexión a Internet para dependencias del proyecto y, si lo deseas, para descargar modelos GGUF.
- Opcionales: `restic` para copias de seguridad y `tmux` en el equipo remoto.

## Compilar e instalar

En la raíz del repositorio:

```bash
./scripts/build-native-macos.sh
open dist/nia_.app
```

Se genera **`dist/nia_.app`**. El script compila Rust, SwiftUI y el motor local de inferencia; solo publica el bundle cuando terminan la compilación y las comprobaciones. La firma es local de desarrollo, sin notarización pública.

El ejecutable interno se llama `nia`: `nia_.app/Contents/MacOS/nia`. Si deseas un acceso por línea de comandos a la aplicación gráfica:

```bash
mkdir -p "$HOME/.local/bin"
ln -sf "$(pwd)/dist/nia_.app/Contents/MacOS/nia" "$HOME/.local/bin/nia"
```

Asegúrate de que `$HOME/.local/bin` está en tu `PATH`. Este ejecutable abre la app gráfica; no es una CLI específica de gestión de sesiones.

### Backup cifrado y restauración

```bash
brew install restic
export RESTIC_REPOSITORY="$HOME/nia-test-repo"  # solo para probar
# Configura RESTIC_PASSWORD_FILE o RESTIC_PASSWORD_COMMAND de forma segura.
cargo run --release --bin nia-backup -- init
cargo run --release --bin nia-backup -- backup
cargo run --release --bin nia-backup -- snapshots
cargo run --release --bin nia-backup -- check
```

Para sobrevivir a la pérdida de un Mac, utiliza almacenamiento externo SFTP/S3, conserva la contraseña de recuperación fuera de ambos Macs y prueba una restauración real. Consulta [RECOVERY.md](RECOVERY.md).

## Primeros pasos

La rueda y el trackpad conservan colores, atributos, filas vacías y caracteres Unicode. El trackpad usa la altura real de las filas y no se multiplica el desplazamiento de la rueda. La página consultada queda fija durante los redibujados de fondo; escribir vuelve al prompt y cancela la inercia anterior. Al redimensionar se conserva la primera fila del historial si sigue en el buffer. Las aplicaciones a pantalla completa reciben el protocolo de rueda que solicitan o teclas de cursor si no activan el ratón. Abrir otro panel ya no programa un cambio de foco tardío que pueda anular el siguiente clic.

El scroll del terminal se detiene en el límite configurado (1.000–100.000 filas); ya no salta automáticamente al índice de texto plano. El log ANSI completo y el índice permanecen en disco, y **Ver salida** sigue abriendo la vista textual del historial de comandos. La restauración lee el log al abrir la sesión; un log muy grande puede retrasar esa apertura. Los logs antiguos no registran los tamaños anteriores de ventana, por lo que sus saltos de línea se reconstruyen con el ancho inicial de la rejilla.

1. Abre `nia_.app` y crea una sesión con nombre en la barra lateral.
2. Usa `⌘1` a `⌘9` para cambiar de sesión, arrastra para reordenar y `⌘B` para ocultar/mostrar la barra lateral.
3. En el selector de split elige una segunda sesión y orientación lado a lado o apilada. Haz clic en el panel para dirigir allí el teclado.
4. En **nia_ → Preferencias** (`⌘,`) configura fuente monoespaciada, tamaño, cursor, tema, scrollback e IA.
5. Suelta un archivo o carpeta de Finder para insertar su ruta escapada sin ejecutar el comando.
6. Selecciona para copiar automáticamente. Doble clic selecciona palabra, triple clic línea y Shift+arrastre permite seleccionar un rectángulo. Un aviso nativo de SwiftUI, «Copiado al portapapeles», aparece durante dos segundos en el panel de origen tras copiar correctamente, también con ⌘C y **Copiar enlace**. No intercepta clics ni quita el foco del teclado; otra copia reinicia su duración.

### Comandos con IA

En una sesión **Zsh local** comienza con `?` y pulsa Enter:

```text
?busca los archivos mayores de 1 GB en este directorio
```

nia_ consulta el modelo configurado. Si la ejecución automática está activada, **solo** se ejecutan patrones sencillos aprobados por un validador independiente. Las operaciones complejas o potencialmente destructivas deben revisarse antes de ejecutarse. Que un LLM proponga un comando no significa que sea correcto o seguro.

Hay un modelo Interno pequeño ejecutado bajo demanda con `llama.cpp`, un proveedor **Local** compatible con la API OpenAI (vLLM, Ollama, LM Studio, etc.), y conectores de OpenAI, Anthropic, Gemini y OpenRouter. Las claves de los proveedores se guardan en Keychain. El modelo pequeño solo es apropiado para comandos básicos, no para instalaciones ni configuración de servicios. La interceptación `?` aún se limita a Zsh local; no se garantiza en Bash, Fish ni shells remotas.

Consulta [README-NIA-AI.md](README-NIA-AI.md) y [README-INTERNAL-AI.md](README-INTERNAL-AI.md), teniendo en cuenta que algunos documentos históricos describen versiones anteriores.

### Remote: continuar una sesión de otro Mac

Activa Inicio de sesión remoto en el Mac de origen, configura una clave SSH verificada e instala `tmux` allí. Crea una sesión remota en nia_ usando un alias de `~/.ssh/config`. Los comandos, archivos, CPU y RAM siguen estando en el equipo remoto; SSH transporta la terminal cifrada y autenticada. Cerrar el cliente suele mantener viva la sesión tmux, pero apagar el equipo remoto finaliza sus procesos. Consulta [README-REMOTE.md](README-REMOTE.md).

**Nia Sync ya comparte versiones cifradas de sesiones en la compilación de desarrollo.** Los layouts y el traslado de procesos siguen pendientes. El traspaso mediante backups descrito aquí utiliza copias cifradas, no fusiona dos bases de datos activas. Consulta [README-HANDOFF.md](README-HANDOFF.md).

## Arquitectura

```text
native/Sources/             SwiftUI/AppKit, MTKView e IA
native/include/             Puente C entre Swift y Rust
src/lib.rs                  FFI y sesiones Rust
src/terminal.rs             PTY y emulación VT
src/storage.rs              SQLite y estado persistente
src/history.rs              Historial indexado paginado
src/bin/nia-backup.rs       Backup/restauración con restic
scripts/build-native-macos.sh  Empaquetador nativo
assets/                     Icono
```

**Compatibilidad de datos:** se conserva deliberadamente `~/Library/Application Support/ember-terminal/` para evitar perder sesiones. **No lo borres ni lo renombres** por el cambio de marca. También se mantiene el identificador del bundle `dev.nia.terminal` para conservar las preferencias y acceso a credenciales existentes.

## Rendimiento, privacidad y seguridad

Metal dibuja el terminal y Rust gestiona PTY y sesiones. La IA Interna se ejecuta bajo demanda y utiliza memoria adicional mientras está cargada. No hay mediciones comparativas verificadas que permitan garantizar un consumo concreto de RAM/CPU. Para medir, separa aplicación, shells hijas, GPU e inferencia.

Los historiales y backups pueden contener secretos. Protege el repositorio restic. Al utilizar APIs externas, las consultas se envían al proveedor correspondiente; con Interno se procesan en tu Mac (salvo la descarga inicial de pesos). La autoejecución de comandos cuenta con una lista limitada, pero no es un sandbox de seguridad.

## Estado del proyecto

nia_ es un prototipo en desarrollo. Sigue pendiente un reflow completo para todas las salidas antiguas, hay comportamientos TUI sin validar, la beta de Nia Sync requiere validación real con dos Macs y Nia Remote está en fase experimental. Reporta errores con pasos reproducibles y registros anonimizados.

## Licencia y contribuciones

**MPL-2.0**. Permite uso privado, gratuito y comercial, modificación y redistribución. Al distribuir modificaciones de archivos cubiertos por MPL, debes facilitar su código fuente a los destinatarios bajo la misma licencia. **No obliga a publicar cambios privados ni a abrir un PR público.** Consulta [LICENSE](LICENSE), [LICENSE-NOTICE.md](LICENSE-NOTICE.md) y [CONTRIBUTING.md](CONTRIBUTING.md). Las dependencias y los modelos descargados mantienen sus licencias propias: [THIRD_PARTY.md](THIRD_PARTY.md).

Repositorio: **https://github.com/vicktor/nia_**

## Publicar una release en GitHub

Instala y autentica GitHub CLI (`brew install gh && gh auth login`),
guarda tus cambios en un commit y súbelos al repositorio. Después, desde macOS:

```bash
./scripts/release.sh 0.8.0 --prerelease
```

El script exige un árbol Git limpio, un commit ya publicado y la versión
correcta en `Cargo.toml` y en el bundle. Compila `dist/nia_.app`, comprueba
la firma y la arquitectura, crea un ZIP con `ditto`, calcula SHA-256, crea
la etiqueta y publica el ZIP y la suma de comprobación en
`github.com/vicktor/nia_`. También acepta `--stable` y `--draft`.
La firma actual es de desarrollo (*ad hoc*): **no hay notarización de Apple**.

## Nia Sync (beta)

Esta beta permite compartir versiones cifradas de sesiones mediante Google Drive directo o una carpeta local sincronizada/iCloud Drive. Configura **Preferencias → Sync**, selecciona las sesiones y usa el botón de nube para **Continuar aquí** en otro Mac. No traslada procesos locales, proyectos ni conversaciones internas de agentes. [Configuración, límites y pruebas](README-SYNC.md).

## Edición multilínea

**Shift+Intro** (también Intro del teclado numérico) inserta una nueva línea sin ejecutar en Zsh local. **Intro** normal acepta el bloque completo. nia_ envía Shift+Intro como tecla diferenciada (`CSI 13;2u`), reconocible por aplicaciones de terminal compatibles; no envía un retorno de carro disfrazado. Las shells SSH y otras shells necesitan su propia asignación de esa tecla. La integración Zsh se instala al abrir una sesión con esta compilación; no cambia tus archivos de configuración personales.

Google Drive directo usa autorización en el navegador y tokens en Keychain; no necesita Drive para escritorio. La configuración OAuth se incorpora al compilar, no se pide a cada usuario. [Configuración de distribución](README-SYNC.md#configuración-de-distribución).

Para publicar desde un árbol limpio y subido a GitHub: `./scripts/release.sh 0.8.0 --prerelease`. La descripción es opcional mediante `NIA_RELEASE_NOTES_FILE=/ruta/descripcion.md`; no se requiere un archivo de historial de versiones.
