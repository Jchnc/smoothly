# Smoothly: plan del proyecto

Shell personal para Windows 11: barra, píldora central, Inicio/búsqueda, Alt+Tab y ajustes rápidos.
Nativa, en Rust, hecha para un uso personal y varios monitores.

*28 de diciembre de 2026. "Smoothly" es nombre provisional. Referencia: [fursonek/smooth](https://github.com/fursonek/smooth), commit `bbcdaf1`.*

## 1. Resumen

- **Smooth ya es rápido.** Ganarle solo en velocidad casi no se notaría. La ventaja estará en un alcance más pequeño, más personalización, un perfil por monitor y una estabilidad comprobada.
- **Conservamos su mejor idea:** la app decide *a dónde* va cada cosa y el compositor de Windows la mueve, a los Hz de cada monitor.
- **Cambiamos su estructura:** módulos independientes en lugar de un núcleo que lo conoce todo.
- **Reutilizamos lo difícil ya probado** (teclas, bandeja, barra de tareas, proceso guardián) y escribimos de nuevo la interfaz. Esto implica licencia GPL-3.0 (§4).
- **Nunca te quedas sin barra de tareas.** Es el primer requisito, por delante de cualquier función.

## 2. Punto de partida

### Smooth medido

| | Smooth 0.6.0 |
|---|---|
| Memoria privada | 66 MB (+2 MB del guardián) |
| Hilos | 46–54 (en una muestra de 46, 19 con nombre propio) |
| CPU en reposo | 0.2–0.9 % de un núcleo (muestras de 20 y 30 s) |
| Código Rust | unas 43 000 líneas, casi la mitad en `shell` |

Son muestras cortas y sirven de orientación. La fase 0 fija la línea base con una medición repetible.

## 3. Qué aprendemos de Smooth

**Lo que copiamos como principio**

1. Los resortes corren en el compositor: si la app se ocupa, la animación no se traba.
2. Cada pieza de vidrio depende de cinco números (x, y, ancho, alto, radio), así que sus partes no se desfasan.
3. Cada animación se puede interrumpir conservando posición y velocidad.
4. El programa duerme cuando no pasa nada. No hay bucle de dibujo.
5. El gancho de teclado vive en su propio hilo y casi no hace nada.
6. Un segundo proceso devuelve la barra de Windows si el principal muere.
7. Se dibuja por software (WARP) y la GPU solo compone. Su autor midió 31 MB frente a 110 MB.

**Lo que hacemos distinto**

| En Smooth | Consecuencia | En Smoothly |
|---|---|---|
| Las islas son una lista cerrada en el código | Añadir una obliga a tocar muchos archivos | Un módulo por isla, con un contrato común |
| Los cambios se avisan con 32 bits y ya usa 30 | Casi no queda espacio para crecer | Cada módulo declara sus propias señales |
| `app.rs` tiene 2 985 líneas y centraliza el estado | Cuesta cambiar algo sin afectar al resto | Núcleo pequeño, estado dentro de cada módulo |
| Pocos controles visuales | Sus usuarios piden ajustar sombra, opacidad y tamaño por monitor | Todo sale de un archivo de tema |
| 16 idiomas y muchos perfiles de uso | Más código y más casos | Inglés y español, y tu flujo |
| Fallos abiertos en juegos, bandeja y reposo | Son justo los momentos críticos | Pruebas específicas para esos tres casos |

## 4. Decisiones técnicas

| Tema | Decisión | Por qué |
|---|---|---|
| Lenguaje | Rust estable | Rápido, seguro y ya instalado |
| Interfaz | Windows.UI.Composition + Direct2D/DirectWrite | Animación fuera de nuestro hilo. Sin Electron, WebView ni WinUI |
| Biblioteca `windows` | 0.62.2 fija, igual que Smooth | La actual (0.101) reorganizó las API de Win32. Se migra aparte y de una sola vez |
| Código base | `motion`, `shapes` y `compose` completos (MIT/Apache) + piezas elegidas de `platform` y `core` (GPL) | Evita redescubrir comportamientos no documentados de Windows |
| Licencia | GPL-3.0, conservando los avisos originales | Es lo que exige reutilizar esas piezas |
| Extensiones | Módulos compilados + una isla que muestra JSON de un archivo o comando | Personalizable sin cargar un motor de plugins |

**Sobre la licencia:** para uso personal, la GPL no te obliga a nada. Si algún día distribuyes el programa, tendrías que ofrecer su código. Si quieres poder cerrarlo o venderlo, usaríamos solo los tres crates MIT/Apache y reescribiríamos el resto sin copiar. Es viable, pero más lento y arriesgado.

### Estructura

```
crates/
  motion  shapes  compose    base visual (de Smooth, MIT/Apache)
  core                       reglas sin Windows: diseño, tema, búsqueda, configuración
  platform                   Windows: ventanas, teclas, audio, medios, bandeja, juegos
  modules                    apps · pill · memory · cpu · gpu · ai · status · custom
  shell                      bucle, superficies, entrada, paneles
  guard                      proceso guardián, ejecutable propio y mínimo
  bench                      mediciones y pruebas de resistencia
```

Contrato de un módulo, en versión simplificada:

```rust
trait Module {
    fn signals(&self) -> &[Signal];               // qué lo despierta
    fn update(&mut self, e: &Event) -> Repaint;   // nada, valor o completo
    fn island(&self, ui: &mut Ui);                // en la barra
    fn panel(&self, ui: &mut Ui);                 // al abrirse
}
```

Un módulo que no está en pantalla no recibe eventos, no consulta nada y no ocupa memoria gráfica.

### Flujo

```
Windows (eventos) ─► hilos de servicio ─► cola ─► hilo de interfaz ─► compositor ─► los Hz de cada monitor
teclado ─► hilo propio, solo clasifica ──┘        pinta solo lo que cambió
```

## 5. Rendimiento: presupuesto, no promesas

Son metas. Se comprueban al cerrar cada fase, y una regresión de más del 10 % bloquea el cierre.

| Métrica | Hoy (Smooth) | Meta |
|---|---|---|
| Memoria privada, dos monitores | 66 MB | ≤ 40 MB |
| Hilos | 46–54 | ≤ 30 |
| CPU en reposo | 0.2–0.9 % de un núcleo | ≤ 0.2 % |
| CPU durante un juego | por medir | ≤ 0.05 %, sin consultas periódicas en el monitor del juego |
| Arranque hasta ver la barra | 120–150 ms (dato de su autor) | ≤ 120 ms |
| Tecla Win hasta entregar el panel al compositor, p95 | por medir | ≤ 7 ms (un cuadro a 144 Hz) |
| Resultados de apps por letra, p95 | por medir | ≤ 3 ms |
| Gancho de teclado, p99 | por medir | ≤ 0.1 ms |

**Cómo se consigue**

1. **Paneles preparados:** Inicio y el panel central se pintan en un momento libre. Abrirlos es solo animarlos. Su memoria se libera tras un rato sin uso.
2. **Repintado mínimo:** si cambia el "41 %" de la CPU, se pinta ese número y no la isla entera.
3. **Eventos antes que consultas:** solo se consulta lo que Windows no avisa (CPU, RAM, GPU), en un único temporizador compartido y solo si se ve.
4. **Un grupo pequeño de hilos** para iconos, archivos y red. Hilo propio solo para teclado, bandeja y barra de tareas.
5. **Arranque por etapas:** primero la barra con el último estado guardado, y después el resto.
6. **Caché de iconos en disco**, ya decodificados al tamaño exacto.
7. **Vidrio adaptable:** en vivo de fábrica. Si la medición muestra coste en juegos, se cambia solo a la versión con el fondo ya desenfocado.

## 6. Alcance

### v1: sustituye a Smooth en tu día a día

- **Barra** con siete islas (ver *Diseño*), reordenables, y perfil propio por monitor: tamaño, islas y cuándo se oculta.
- **Apps:** iconos, etiquetas, vistas previas en vivo, fijadas, arrastrar un archivo a una app.
- **Píldora:** música con onda, volumen, temporizador, notificaciones, micrófono en uso y aviso de límites de IA.
- **Inicio y búsqueda:** apps, juegos de Steam, ajustes, archivos, cálculos y comandos propios.
- **Alt+Tab** con ventanas en vivo, filtro al escribir y salto por número.
- **Controles:** sonido y volumen por app, brillo, Bluetooth, red y bandeja.
- **Isla de IA:** límites de Claude, Codex y T3 Code.
- **Modo juego:** libera la pantalla del juego y mantiene la barra en el otro monitor.
- **Tema en un archivo**, aplicado al guardar.

### v1.x: lo que lo hace mejor para ti

- **GPU:** VRAM y temperatura (el uso ya va en el panel Rendimiento de la v1).
- **Agentes de T3 Code** en la píldora: terminado, tiene una pregunta, necesita permiso. Un clic abre el hilo.
- **Escenas:** *Trabajo*, *Juego* y *Noche* como comandos de la búsqueda, no como otro control en los paneles.
- **Comandos propios** en la búsqueda: abrir un proyecto, lanzar un script, cambiar de audio.
- **Isla personalizada** desde JSON.

### Fuera, a propósito

Clima, GitHub, tiempo de pantalla, asistente de chat, 14 idiomas más, Windows 10, ARM, actualizador automático y tienda de plugins. Los FPS quedan aparte: medirlos bien exige una captura de eventos con permisos especiales.

### Diseño

Base elegida: islas de vidrio oscuro con acento amarillo ([design/islas.html](design/islas.html)). Versión más elaborada, **aprobada** y la que se construye: [design/islas-vivas.html](design/islas-vivas.html).

| Isla | Abre |
|---|---|
| Inicio | Aplicaciones que no están en la barra, recientes, búsqueda, todas las apps y apagado |
| Apps | Las ventanas de cada app |
| Pieza central | Lo que muestra: música, volumen o agente; el temporizador lleva al reloj |
| CPU, GPU y RAM | Rendimiento |
| Aros de IA | Límites y agentes |
| Red y sonido | Controles |
| Segundo plano | Los programas de la bandeja, con sus menús |
| Fecha y hora | Notificaciones, calendario y temporizador |
| Pestaña final | Nada: muestra el escritorio y devuelve las ventanas |

Todos los paneles empiezan igual: título a la izquierda y, si los hay, sus ajustes a la derecha.

1. **Una isla, un panel. Una función, un lugar.** Un solo panel abierto a la vez, alineado con su isla.
2. **Redondeo configurable con un solo valor** (0 a 32 px, 24 de fábrica) en Ajustes y en el archivo. El resto lo calcula una única función: interior = exterior − margen, con un mínimo suave de hasta 4 px. La barra se topa en 24, la mitad de su alto.
3. **La barra no se mueve** al cambiar de app, canción o cifras: los anchos son fijos.
4. **Pieza central por prioridad:** volumen, agente, temporizador, música.
5. **El acento marca** todo lo encendido y todas las cifras dibujadas. Los avisos tienen un color aparte que nunca se le parece.
   **Las islas se pueden unir** en un solo cristal: arrastrando una sobre otra (los bordes y los huecos solo la cambian de sitio), desde su menú o desde Ajustes.
6. **Los iconos reales no se recortan:** cada programa conserva la forma del suyo.
7. **Cada panel tiene una pieza propia** (en Islas vivas): regla del temporizador, hilos del procesador, previsión de consumo de IA, pantallas a escala y arco del día.
8. **Las notificaciones son discretas:** caben dentro de la pieza central (foto con la app en la esquina, título y una línea) y no tapan la pantalla. Duran 5 s y, si hay más, se ve "+n". Al dejar el cursor 0,18 s se despliegan por encima de la barra en una sola silueta, sin mover las demás islas: hasta 3 completas y "Y n más". Un clic abre la app; en los códigos, copia. Los permisos de agentes esperan en pequeño y muestran Rechazar y Permitir al acercarse. Ajuste "Avisos": Discretos (de fábrica), Completos o Solo un punto. Con No molestar van directas a la lista.
9. **Monitores:** con 1, solo la barra de brillo; con 2, se arrastra sobre cada pantalla; con 3 o más, plano a escala con la posición que informa Windows, eliges uno o "Ajustar todas". Los que no aceptan órdenes de brillo se atenúan con un velo que no sale en las capturas.
10. **IA en lenguaje claro:** cuánto queda, cuándo se renueva y si alcanza al ritmo actual. La previsión es una proyección lineal del consumo de la sesión; no se muestra con menos de 10 minutos de datos.
11. **Isla de rendimiento:** CPU, GPU y RAM, cada una con su dibujo; se elige cuáles mostrar, también VRAM, temperatura, disco y red. Pasa a amarillo desde el 85 %.

### Ejemplo de personalización

```toml
[theme]
accent = "#facc15"
glass  = { mode = "live", tint = 0.30, blur = 28, shadow = 0.4 }
shape  = { radius = 24, gap = 8, height = 48, icon = 22 }
motion = { style = "springy", speed = 1.4 }

[monitor.main]
islands = ["start", "apps", "pill", "performance", "ai", "controls", "clock"]

[monitor.left]
islands = ["apps", "clock"]
in_game = "keep"          # sigue visible mientras juegas en el principal
```

## 7. Fases

Cada fase termina en algo que se puede usar y no se cierra sin cumplir su condición.

| Fase | Entrega | Se cierra cuando |
|---|---|---|
| **0. Cimientos** | Proyecto, crates base, banco de medición, una pieza de vidrio animada en ambos monitores | Línea base de Smooth medida. La animación no se traba con el hilo principal bloqueado 500 ms |
| **1. Seguridad** | Ocultar y devolver la barra de tareas, guardián, `--try`, `--restore` | 100 cierres forzados seguidos y la barra vuelve en los 100. También al reiniciar Explorer |
| **2. Barra** | Módulos, tema, perfiles por monitor, apps, CPU, memoria y estado | Una jornada en modo `--try` junto a la barra de Windows sin fallos |
| **3. Píldora y paneles** | Medios, volumen, notificaciones, panel central, ajustes rápidos y bandeja | Presupuesto cumplido. Aparecen todos los iconos de bandeja que muestra Windows |
| **4. Teclado** | Tecla Win, búsqueda y Alt+Tab | Metas de latencia cumplidas. Ninguna tecla queda pulsada tras bloquear la sesión o abrir una ventana de administrador |
| **5. Tu día a día** | IA, modo juego, ajustes visuales, instalación. **Reemplaza a Smooth** | Siete días de uso sin caídas y sin volver a Smooth |
| **6. A tu medida** | GPU, agentes, escenas, comandos e isla JSON | Cada función cumple el presupuesto por separado |

El orden responde al riesgo: primero lo que puede dejarte sin escritorio y luego lo vistoso. La fase 0 decide si la base visual sirve. Si falla, se replantea antes de invertir más.

El código de cada fase lo escribo yo y es cuestión de horas. Lo que marca el calendario son las pruebas de uso real, sobre todo los siete días de la fase 5.

**Estado (29 de diciembre de 2026):** está escrito todo lo de la v1 y la v1.x.

| Comprobado | Cómo |
|---|---|
| Barra, paneles, arrastrar archivos a una app, búsqueda (apps, archivos, configuración, cálculos, comandos), menús, ajustes en vivo, vistas previas, avisos, isla propia, memoria de la gráfica | `--try` con datos reales |
| Hasta 3 pantallas, cada una con sus islas | `--try` con el monitor partido en 2 y 3; falta con dos monitores físicos |
| La animación sigue con el hilo principal ocupado | `--stage`: 4 de 4 capturas distintas durante 150 ms de bloqueo |
| Instalar, actualizar, iniciar con Windows y desinstalar no dejan restos | Prueba automática con registro y carpetas aislados |
| Sin fugas | 360 aperturas de panel: de 25,7 a 30,7 MB privados, identificadores estables |
| Reposo | 0,16 % de un núcleo. Unos 40 hilos, sobre los 30 previstos; la mitad son de Windows |

Falta probar, porque exige cerrar Smooth: ocultar y devolver la barra de tareas, los 100 cierres forzados, la tecla Windows, Alt+Tab, la bandeja, el modo juego y las latencias de teclado. Hasta entonces no conviene dejarlo como barra única.

## 8. Calidad y riesgos

**Pruebas**

- `core` con pruebas unitarias. Los lectores de datos externos reciben datos basura y no deben fallar.
- Imágenes de referencia de cada vista. Un cambio visual inesperado se detecta solo.
- Resistencia: abrir y cerrar paneles 10 000 veces sin que crezcan memoria ni identificadores de Windows.
- Lista manual por versión: suspender y reanudar, desconectar un monitor, reiniciar Explorer, juego en pantalla completa, app de administrador al frente.

**Riesgos**

| Riesgo | Respuesta |
|---|---|
| Quedarte sin barra de tareas | Guardián separado, estado escrito *antes* de ocultar nada y `--restore` |
| Smooth y Smoothly pelean por la barra | Mientras se desarrolla, solo modo `--try` y carpeta de datos propia. Nunca los dos en modo completo |
| Una actualización de Windows rompe algo no documentado | Cada truco aislado en `platform`. Si falla, se apaga esa función y el resto sigue |
| Defender lo marca como virus (le pasa a Smooth) | Compilación local, sin compresores ni inyección. Firma de código si se distribuye |
| Conflicto con antitrampas | Sin inyección ni lectura de otros procesos de juego. Gancho de teclado mínimo y desactivable por juego |
| El alcance crece sin control | Nada entra en la v1 fuera de §6 |

**Privacidad:** sin telemetría ni cuenta. La v1 no necesita conectarse a internet; solo la búsqueda web abre tu navegador.

## 9. Por confirmar

1. **Licencia.** GPL-3.0, confirmada.
2. **Monitor izquierdo.** ¿Barra completa o reducida? *Por defecto: solo apps y estado.*
3. **Estilo.** Elegido: islas (ver *Diseño* en §6).
4. **¿Qué te molesta hoy de Smooth?** Es lo que más puede cambiar las prioridades.
