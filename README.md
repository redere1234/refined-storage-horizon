<p align="center">
  <img src="icon.png" alt="Refined Storage Horizon" width="160">
</p>

<h1 align="center">Refined Storage Horizon</h1>

<p align="center">
  <b>Toda tu base en una sola red. · Your whole base in one network.</b><br>
  <sub>Port de / Port of <a href="https://github.com/refinedmods/refinedstorage2">Refined Storage 2</a> para <a href="https://playhorizon.dev">Horizon</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/versi%C3%B3n-2.6.7-3b82f6?style=for-the-badge" alt="version 2.6.7">
  <img src="https://img.shields.io/badge/Horizon-Nightly%202026--12--31-8b5cf6?style=for-the-badge" alt="Horizon Nightly 2026-12-31">
  <img src="https://img.shields.io/badge/Minecraft-26.4.1-22c55e?style=for-the-badge" alt="Minecraft 26.4.1">
  <img src="https://img.shields.io/badge/licencia-MIT-f59e0b?style=for-the-badge" alt="MIT">
</p>

<p align="center">
  <a href="#-espa%C3%B1ol">🇪🇸 Espa&ntilde;ol</a> · <a href="#-english">🇺🇸 English</a>
</p>

---

## 🇪🇸 Espa&ntilde;ol

> Se acabaron los cofres por todas partes. Mete cada ítem y cada fluido en discos, conéctalo todo con cable y sácalo desde una sola rejilla. Busca, fabrica y automatiza sin moverte.

### ✨ Qué trae

| | Bloque | Para qué sirve |
|---|---|---|
| ⚡ | **Controlador** | El corazón de la red. Tiene su propia energía (cualquier mod de energía lo carga; se desactiva en *Opciones > Mods*) y guarda 32 000 FE. |
| 🔌 | **Cable** | Une la red. En 16 colores para separar redes vecinas. |
| 💾 | **Unidad de Disco y bloques de almacenamiento** | Discos de ítems (1k a 64k y creativo) y de fluidos (64k a 4096k y creativo). |
| 🧮 | **Rejillas** | De almacenamiento, de fabricación, de patrones y de fluidos. También **Rejilla portátil** y **Panel inalámbrico**. |
| 🔁 | **Importador / Exportador / Interfaz** | Mueven ítems entre la red y tus máquinas o cofres. |
| 🏗️ | **Constructor / Destructor** | Colocan y rompen bloques por ti. |
| 📦 | **Almacenamiento externo** | Lee el contenido de otros inventarios como parte de la red. |
| 🤖 | **Autofabricador** | Con su **Gestor** y **Monitor**: pide 64 de algo y la red lo fabrica, probando todos los patrones de un mismo ítem. |
| 📡 | **Relay, Emisor y Receptor de red, Transmisor inalámbrico** | Lleva la red lejos o enciéndela y apágala con redstone. |
| 🔒 | **Gestor de seguridad** | Tarjetas y permisos por jugador. |
| 📊 | **Detector, Monitor de almacenamiento, Interfaz de discos** | Vigila cantidades y gestiona discos. |
| 🖥️ | **Monitor de red** (y su versión inalámbrica) | Todos los dispositivos de la red con su consumo, prioridades y ajustes, y la energía y el almacenamiento de la red. |
| ⬆️ | **Mejoras y logros** | Velocidad, stack, fortuna, toque de seda y regulador. |

### 📥 Instalar

Este zip trae el **código fuente** (sin `mod.wasm`, porque hay que compilarlo para tu SDK): compílalo tú con los pasos de abajo y coloca el `.hmod` resultante en tu carpeta de mods.

1. Usa **Horizon Nightly 2026-12-31** (build `b7fad5b`).
2. Compila (ver *Compilar*) y pon el `.hmod` en tu carpeta de mods de Horizon.
3. Abre el juego.

### 🛠️ Compilar

```sh
cargo horizon-mod build --wasm
```

SDK fijado en `b7fad5b4222906033b3a3621924169e9256b1eee`, API 0.2, Rust 1.99.1.

### 📜 Cambios

**2.6.7**
- **Arreglado: el Gestor de seguridad no abría su pantalla** («… is not available yet» en la barra de acción). Desde la 2.6.5 tiene 18 ranuras de tarjeta + 1 de tarjeta de respaldo (19), pero `menu/gestor_seguridad.json` seguía declarando 9 ranuras y 6 datos; Horizon descarta el menú de un contenedor cuyo tamaño no coincide con el de su tipo de menú. Ahora declara 19 ranuras y 23 datos (estado, tarjetas, respaldo, modo redstone y una por ranura). Revisados los demás bloques con menú: todos coinciden. `verify.py` comprueba ahora que las ranuras de cada menú coinciden con el código.
- **Sin arte de Mojang**: se quitan `warning.png`, `search.png`, `set.png` y `slot.png` (copias de los sprites del juego que trae RS 3.5.0); el aviso del Transmisor de red, la lupa del Monitor de red y la marca de «Aplicar» se dibujan con los sprites del propio juego `minecraft:icon/unseen_notification`, `minecraft:icon/search` y `minecraft:icon/checkmark` (`slot.png` no se usaba).
- Sin avisos de compilación (constantes y funciones sin usar) y GitHub Actions en sus versiones para Node 24 (`checkout@v7`, `setup-python@v7`, `cache@v6`, `upload-artifact@v7`, `download-artifact@v8`).

**2.6.6**
- **Más pantallas como Refined Storage 3.5.0**:
  - **Unidad de discos** y **bloques de almacenamiento** (`AbstractProgressStorageScreen`, 176 × 223): la etiqueta «Discos» en (60, 42), la barra de progreso de RS (18 × 72) en (98, 53) en la Unidad y en (79, 53) en los bloques (que ahora usan `storage.png`), con el tooltip «Almacenado: x / y (z %)», y los **botones laterales** de RS 3.5 fuera del panel: modo redstone, modo de filtro, modo difuso, modo de acceso, **prioridad** (abre la pantalla de Prioridad; CTRL: solo meter, ALT: solo sacar) y vaciar excedente. Ya no hay botones ni textos dentro del panel.
  - **Autofabricador**: el botón de prioridad abre la pantalla de **Prioridad** de RS 3.5 (antes ±1 por clic), en el orden de RS (bloqueo, prioridad, visible en el gestor) y con su ayuda.
  - **Relé**: la pantalla de RS 3.5 (`generic_filter.png`, 176 × 137, inventario en 55) con los botones laterales a la izquierda: modo redstone, pasar todo y luego energía, seguridad, autofabricación y almacenamiento (ocultos mientras pasa todo).
  - **Rejilla portátil**: el disco en el panelito a la izquierda (30 × 26 en −27, 3; ranura en −19, 8), los botones laterales debajo de él y, con la batería activada, la **barra de energía** de RS en (171, alto − 81) sobre `portable_grid.png`.
  - **Pantalla de cantidad** (`ResourceAmountScreen`, `resource_amount.png`, 180 × 99) para la **Interfaz**: clic derecho en una casilla configurada; +1 / +10 / +64, −1 / −10 / −64, el ítem, y Cancelar / Restablecer / Aplicar (1 a 64).
  - Botones laterales de la **Rejilla**, el **Controlador**, el **Gestor de autofabricación** y la **Interfaz de discos** en el sitio exacto de RS 3.5 (x = −20, y = 6 + 20 · i).
- **Compilado para la Nightly 2026-12-31 (`b7fad5b`)** con el `cargo-horizon-mod` actual: el `.hmod` principal lleva su tabla de usos de la API, así que `cargo horizon-mod fits` (y el Launcher) saben en qué builds funciona (#4). Los `.hmod` con sufijo `-nightly-2026-12-29` y `-nightly-2026-12-27` son para las anteriores.

**2.6.5**
- **Pantallas pequeñas de Refined Storage 3.5.0**, dibujadas encima de la del bloque como en RS:
  - **Prioridad** (`priority.png`, 172 × 92): campo de cantidad, +1 / +5 / +10 y −1 / −5 / −10, y Cancelar / Restablecer / Aplicar. Se abre con el botón lateral de prioridad de la Unidad de discos, los bloques de almacenamiento, el Almacenamiento externo y el Autocrafteador (CTRL: solo meter, ALT: solo sacar), con el tooltip de RS 3.5.
  - **Tarjeta de seguridad** (`security_card.png`): una casilla y un botón de restablecer por permiso; se abre con clic derecho sobre una tarjeta en el Gestor de seguridad.
  - **Detector**: la cantidad se escribe en su propio campo (`amount_with_inventory.png`, 176 × 188, con +1 / +10 / +64 y −1 / −10 / −64).
- **Importador, Exportador, Constructor, Destructor y Almacenamiento externo** con `generic_filter.png` y las coordenadas de Java de RS 3.5; el Detector y el Almacenamiento externo ya no tienen ranuras de mejora (como en RS 3.5).
- **Gestor de seguridad** como en RS 3.5: 18 ranuras de tarjeta y una de Tarjeta de respaldo (solo aceptan su tarjeta), modo redstone (inactivo no protege) y ayudas en las ranuras.
- **Monitor de almacenamiento**: clic izquierdo en el frente saca lo que muestra; inactivo por redstone no muestra nada; tooltips de filtro vacío y de vaciar el filtro.
- **Transmisores de red e inalámbrico** con las pantallas de RS 3.5 (título, línea de estado con icono de aviso, «Inventario») y texturas actualizadas.
- Botones laterales de 18 × 18 como `AbstractBaseScreen.addSideButton` de RS 3.5.

**2.6.4**
- **Rejilla de fluidos** e **Interfaz de fluidos**: migradas al panel oficial de Refined Storage 3.5.0 (`generic_filter.png` / `importer.png`), completando la migración visual de **todas** las interfaces del mod (ya no queda ninguna pantalla usando `machine_frame` plano fuera de los fallbacks).

**2.6.3**
- **Todas las pantallas con las texturas oficiales de Refined Storage 3.5.0 (MIT)**:
  - **Interfaz de discos**: usa `disk_interface.png` oficial con las coordenadas exactas de Java (filtro en `y = 20`, columnas en `x = 44 / 116, y = 57`, etiquetas `IN`/`OUT` en `y = 45`, inventario en `y = 129`, etiqueta en `y = 117`) y los 4 botones laterales desplazados con `TXS_X`.
  - **Monitor de almacenamiento**: usa `storage_monitor.png` oficial con la ranura fantasma exacta en `(79, 19)` (ítem en `80, 20`) y el botón lateral de modo difuso / exacto.
  - **Gestor de seguridad**: usa el panel oficial con las 9 ranuras integradas en `y = 20`, manteniendo el editor de permisos integrado.
  - **Relé**: usa la textura de panel oficial (`generic_filter.png` / `importer.png`) en lugar del marco plano dibujado por código.

**2.6.2**
- **Detector**: añadido el botón lateral de **modo difuso / exacto** (`~` / `=`), como en RS 3.5.0. El conteo ya respetaba este modo y ahora puede cambiarse desde la pantalla.
- **Monitor de almacenamiento**: añadido el botón lateral de **modo difuso / exacto** (`~` / `=`) con el diseño de botones laterales de RS 3.5.0 y su tooltip. En modo difuso (por defecto) cuenta e inserta por ítem sin importar componentes (encantamientos, daño, etc.); en modo exacto solo coincide la misma pila.
- **Monitor de red**: ahora también muestra el modo difuso del Monitor de almacenamiento en los detalles del dispositivo.

**2.6.1**
- **Arreglado: el Monitor de red echaba de la partida** («Conexión perdida — a mod's payload handler failed (refined_storage_horizon)»). La lista de dispositivos viaja del servidor al cliente en un texto, y Horizon no deja que un texto de un paquete pase de 4096 bytes: en cualquier red con más de unos pocos dispositivos la respuesta no se podía enviar y el error terminaba en desconexión. Ahora la lista va en trozos y se junta al llegar (también la del Monitor de autofabricación, si es muy larga).
- Todos los paquetes del mod son a prueba de fallos: un ítem con datos enormes (un libro escrito, una caja con muchas cosas) se deja sin mostrar en vez de desconectar, una red con más tipos de ítems de los que caben en un paquete se recorta, y un paquete que llega en mal momento o con valores desconocidos se ignora.
- Compilado para la **Nightly fbf1ec3 (29 de diciembre)**; los `.hmod` con sufijo `-nightly-2026-12-27` y `-nightly-2026-12-25` son para las anteriores.

**2.6.0**
- Comparado otra vez con **Refined Storage 3.5.0** (Fabric), pantalla por pantalla y mecánica por mecánica (ver `GAP_ANALYSIS.md`).
- **Rejilla de patrones: modos Cortapiedras y Mesa de herrería**, como RS 3.5.0: cuatro pestañas de tipo a la derecha (fabricación, procesado, cortapiedras y herrería). **Cortapiedras**: pon la entrada en la ranura de la izquierda y elige el resultado en la lista (cuatro por fila, con la rueda del ratón o la barra). **Herrería**: plantilla, base y material en sus tres ranuras y el resultado al lado. Se codifican patrones de cortapiedras y de herrería que el **Autofabricador** fabrica con las recetas del juego (y de los data packs); su descripción dice su tipo. En estos dos modos, lo que quede en las demás casillas de la matriz vuelve a la red.
- **Modo redstone en las Rejillas** (de almacenamiento, de fabricación y de patrones; la portátil no tiene red): el primer botón lateral, como RS. Con la señal en contra la rejilla queda inactiva (en gris, sin clics) y no gasta energía.
- **Emisor de red y Transmisor inalámbrico con la pantalla de RS 3.5.0**: 176 × 137, la Tarjeta de red arriba a la izquierda (Emisor) o las cuatro Mejoras de alcance en un panel a la derecha (Transmisor), el icono de transmisión (una antena animada) con el estado al lado y el botón lateral de **modo redstone**: inactivo, el Emisor no enlaza y el Transmisor no da alcance. Texturas propias con la disposición de RS.
- **Batería de RS 2** (1.000 FE) en la **Rejilla inalámbrica**, el **Monitor de autofabricación inalámbrico**, el **Monitor de red inalámbrico** y la **Rejilla portátil**: barra de energía bajo el ítem y la línea «Energía: … / 1,000 FE»; se cargan con cualquier mod de energía (la Rejilla portátil también colocada, por cualquier cara) y la portátil guarda su energía al romperla. **Gastarla** (5 FE al abrir un objeto inalámbrico y por cada inserción o extracción en la rejilla) es una opción nueva de *Opciones › Mods* («Los objetos inalámbricos gastan su batería (RS 2)»), **desactivada por defecto** para que tus objetos sigan funcionando sin cargador. Los creativos no tienen batería.
- Compilado para la **Nightly 32847fd (27 de diciembre)**; el `.hmod` con sufijo `-nightly-2026-12-25` es para la anterior.

**2.5.0**
- Comparado a fondo con **Refined Storage 3.5.0** (Fabric): todas sus pantallas, texturas, recetas y mecánicas (ver `GAP_ANALYSIS.md` en la rama).
- **Monitor de red** nuevo (en 16 colores), el de RS 3.5.0: a la izquierda la lista de dispositivos (agrupada por tipo, por categoría o sin agrupar; filtrada por categoría; ordenada por nombre, uso de energía o prioridad de meter/sacar; buscador) y a la derecha los detalles: la página «Red» con la energía (almacenada, uso por tick, dispositivos) y los discos y bloques de almacenamiento, o el consumo, el estado y los ajustes de cada dispositivo o grupo (redstone, filtro, difuso, acceso, prioridades, mejoras, modo del Detector, alcance del Transmisor, patrones…). Con las texturas y botones laterales originales de RS. Receta y logro de RS.
- **Monitor de red inalámbrico** (y creativo): Mayús + clic derecho en un bloque de la red lo enlaza; clic derecho o su tecla (*Controles*) abre el Monitor de red de esa red al alcance de un Transmisor inalámbrico.
- **Controlador** con la pantalla de RS 3.5.0: una barra de energía centrada (con su tooltip «Almacenado: … (… %)», uso y dispositivos) y el botón lateral de **modo redstone** (inactivo, no da energía a la red). La lista de dispositivos se fue al Monitor de red, como en RS 3.
- **Prioridad de meter y de sacar por separado**, como RS 3.5.0, en la Unidad de disco, los bloques de almacenamiento y el Almacenamiento externo: clic cambia las dos, **CTRL + clic** solo la de meter y **ALT + clic** solo la de sacar. La red mete por una y saca por la otra. Los mundos anteriores usan su prioridad para las dos.
- **Rejillas**: el tipo de vista tiene los cuatro de RS 3.5.0 (Todo, Autofabricable, No autofabricable y **Almacenado**); «No autofabricable» ya no muestra también lo autofabricable.
- **Consumo de energía de RS 2** (opcional, *Opciones › Mods*): el Controlador gasta el consumo por tick de cada dispositivo de RS 3.5.0 (Rejilla 10, Unidad de disco 10 + 4 por disco, mejoras…). Desactivado por defecto para que las redes de tus mundos sigan igual.
- Compilado para la **Nightly 32847fd (27 de diciembre)**.

**2.4.3**
- Compilado para la **Nightly 32847fd (27 de diciembre)**, la del juego actual: los bloques vuelven a soltarse al romperlos. El `.hmod` sin sufijo es para esa Nightly; el de sufijo `-nightly-2026-12-25` es para la anterior.

**2.4.2**
- **Pantallas como RS 2**:
  - **Monitor de autofabricación**: rehecho como el de RS 2: lista de tareas a la izquierda (con su porcentaje), celdas con los recursos de la tarea elegida a la derecha (Programado / Procesando / Fabricando, con sus colores), botones «Cancelar» y «Cancelar todo» y sin inventario. Siempre hay una tarea elegida mientras haya alguna.
  - **Interfaz de discos**: fila de filtro arriba, columnas «Entrada» y «Salida» de 3 discos con la flecha entre ellas, y los botones de redstone, transferencia, filtro y difuso a la izquierda por fuera, como RS 2. Lo que hubiera en los huecos viejos pasa solo a los visibles.
  - **Autofabricador**: «Editar» justo después del nombre y el estado de cadena a la derecha («Sin encadenar», «Encadenado»…), sin la franja vacía antes del inventario.
  - **Rejilla de patrones**: las pestañas de tipo (mesa de trabajo y horno) a la derecha, una debajo de otra, con la elegida iluminada.
  - **Interfaz**: sin la etiqueta «Exportando», como RS 2.

**2.4.1**
- **Autofabricación que sobrevive al salir del mundo**: los trabajos en curso se guardan siempre en la Rejilla que los lanzó y se reanudan al volver (antes, si no cambiaba nada más, la cola no se guardaba y al salir y entrar se perdía).
- **Autofabricador**: en el suelo o contra una pared queda de pie, con la parte de arriba hacia arriba; contra un horno, cofre u otra máquina pone su parte de arriba hacia ella para meterle los ítems, como en RS 2.
- **Unidad de disco**: los discos vuelven a tener su color; la luz se toma bien del bloque de enfrente.
- **Interfaz de disco**: el texto de estado ya no se monta sobre «Filtro».
- **Rejilla de patrones (procesado)**: el botón de borrar la receta se mueve a la derecha de las salidas, como en RS 2, en vez de quedar encima de ellas.
- **Controlador**: como en RS 2, su ítem muestra la barra de energía y guarda la energía al romperlo y volverlo a poner (el creativo siempre lleno).
- **Rejilla**: la descripción de cada recurso es la de RS 2 («64 en total», «Clic / CTRL + clic para autofabricar») y la de la búsqueda explica `@`, `#` y `$` como RS 2.
- **Unidad de disco**: la barra de capacidad dice «Almacenado: 468 / 65,536 (0 %)» como RS 2.
- **Ajustes**: quitada la opción «Requerir energía»; la red siempre usa energía y cualquier mod de energía la carga con FE.

**2.4.0**
- **Controlador con poca energía**: las texturas de casi apagado (rojo) y casi encendido (naranja) eran solo la capa brillante de RS con huecos transparentes, y en el juego el bloque se veía como un marco de cristal. Ahora llevan el controlador debajo, como en RS 2.
- **Unidad de disco**: los discos salían negros; ahora toman la luz del bloque de enfrente y se ven con su textura.
- **Interfaz**: el panel lateral de mejoras se dibuja entero, con sus cuatro ranuras.
- **Autofabricador**: se coloca como un horno (de pie, mirando hacia ti) en vez de tumbarse hacia el jugador.
- **Silicio compatible con Energized Power**: el Silicio del mod entra en la etiqueta común `c:silicon` y las recetas de RS aceptan `#c:silicon`, así que sirve cualquiera de los dos silicios en las recetas de los dos mods.
- **Desmontar discos** como en RS 2: Mayús + clic derecho al aire con un disco vacío deja la pieza de almacenamiento en la mano y te da la Carcasa de disco.

**2.3.1**
- **Filtro exacto / difuso** como el modo difuso de RS 2: Importador, Exportador, Constructor, Destructor y Almacenamiento externo tienen un botón lateral nuevo (`~` difuso / `=` exacto); en la Unidad de disco, los bloques de almacenamiento, la Interfaz de disco y la Rejilla con importar / exportar se cambia con clic derecho en el botón de modo de filtro (lista blanca / negra), que muestra un `=` en modo exacto (en la Rejilla, se enciende). En modo exacto cada entrada solo acepta su misma pila (encantamientos, daño, nombre, etc.); en difuso solo cuenta el ítem. Las partidas y filtros guardados antes siguen en difuso, como hasta ahora; las entradas viejas (sin pila guardada) aceptan cualquier pila de su ítem en los dos modos. La Tarjeta de configuración copia también el modo y las pilas.
- **JEI Horizon**: **Mayús + "+"** (transferencia máxima) llena la Rejilla de fabricación con tantos juegos completos como den la red y el inventario, hasta el tamaño de pila de cada ítem; nunca deja juegos a medias.
- **Búsqueda por etiqueta parcial** como RS 2: `#ingot` encuentra cualquier ítem con una etiqueta cuyo nombre lo contenga (`c:ingots/iron`, `c:ingots`…), también las etiquetas de bloque de un ítem de bloque y las de fluido.
- Créditos: el autor figura ahora como **Dinorap4009** (antes también ckris Gamer / Dinorap): es la misma persona que la cuenta de GitHub redere1234.
- Limpieza: sin avisos del compilador (`ACCESS_BOTH` ya se usa).

**2.3.0**
- Para **Horizon Nightly 2026-12-25** (`0342a42`, Minecraft 26.4.1).
- **Búsqueda de la Rejilla al estilo RS 2**: `&&` (y), `||` (o), `!` (no) y paréntesis; palabras juntas se unen con Y. `@mod` busca por mod, `#etiqueta` por etiqueta (`#logs`, `#c:ingots`), `$texto` en el tooltip, y `>64`, `>=`, `<`, `<=`, `=` comparan la cantidad (`<=1k`). El texto entre comillas es una sola palabra. Una búsqueda mal escrita sale en rojo y se busca como texto normal; historial de búsquedas con ↑ / ↓ (hasta 50).
- **JEI Horizon**: el botón **+** de una receta la pasa a la Rejilla de fabricación y a la Rejilla de patrones (primero desde la red, si no del inventario). En la Rejilla de patrones, una receta de horno, alto horno, ahumador o fogata cambia a modo procesamiento con su resultado como salida.
- **Monitor de autofabricación inalámbrico**: comprueba el alcance del transmisor en cada acción, como la Rejilla inalámbrica; fuera de alcance no cancela nada.
- **Almacenamiento externo**: el modo de acceso (solo insertar / solo extraer) lo aplica el propio inventario conectado con los adaptadores del SDK (`InsertionOnly` / `ExtractionOnly`), también para fluidos; los tanques que alcanzan todos los almacenamientos externos de la red se usan como uno solo (`CombinedResourceHandler`), por prioridad.
- **Importador**: recorre solo las ranuras con algo y solo extrae de su destino; **Exportador** e **Interfaz** solo insertan en él. Los tres trabajan también con bloques que solo tienen inventario por la cara que toca el puerto.
- **Energía**: el Controlador se lee con la capacidad de energía de 64 bits (`ENERGY_LONG`).
- Arreglado: lo que el Importador saca y la red no acepta, si el destino no lo vuelve a aceptar, cae al suelo en vez de perderse; lo que el Exportador o la Interfaz sacan de la red y el destino no acepta vuelve a la red o cae al suelo.
- Arreglado: el pequeño tanque de las Rejillas e Interfaces de fluidos ya no pierde fluido si la red acepta menos de lo previsto, ni crea fluido de la nada al cargarse desde la red.
- Arreglado: la cara del destino que usa un puerto ya no se queda puesta para el siguiente puerto.
- Cantidades en la Rejilla al estilo RS 2: 1.2K, 64K, 3M (K mayúscula).
- Incluye la corrección de texturas de la 2.1.9 (barras de desplazamiento con el sprite del propio juego).
- (Estos cambios de almacenamiento externo, puertos, energía y fluidos eran la 2.2.0, que no llegó a publicarse.)

**2.1.9**
- **Texturas**: quitados `scrollbar.png` y `scrollbar_disabled.png` (eran copias de las texturas de Minecraft, que la política del registro no permite en un paquete) y borrada la misma barra de `icons.png`. Las barras de desplazamiento ahora dibujan el sprite del propio juego `container/creative_inventory/scroller` (y `scroller_disabled`). Sin otros cambios.

**2.1.8**
- Para **Horizon Nightly 2026-12-20** (`c666da0`). Adaptado a los cambios del SDK (ranuras de pantalla, orientación de contenedores y ángulos de colocación). Sin cambios de funciones.

**2.1.7**
- **Rejillas**: Mayús + clic en un objeto del inventario del jugador vuelve a meter el montón entero en la red (Rejilla, Rejilla de fabricación, Rejilla de patrones, Rejilla portátil e inalámbrica), como en RS 2; lo que no cabe se queda en la ranura. Desde la 2.1.4 no hacía nada porque la ranura de entrada está oculta.
- **Rejilla de fluidos**: Mayús + clic en un cubo de agua o lava del inventario guarda el fluido en la red y deja el cubo vacío.

**2.1.6**
- Para **Horizon Nightly 2026-12-13** (`7ec3f5b`).
- **Interfaz de discos**: los discos de fluidos van por la ruta de fluidos y el filtro encuentra cualquier entrada que pase (ítems y fluidos).
- **Bloques de almacenamiento**: el ítem del bloque lleva su disco y cada bloque crea su disco una sola vez (ya no se duplican discos).
- **Seguridad**: el permiso Abrir se comprueba en la pantalla de todos los bloques de red; Insertar/Extraer en el Monitor de almacenamiento y con cubos de fluido; Construir al romper un bloque de red.
- **Monitor de almacenamiento**: clic derecho con el ítem que muestra mete el montón que llevas en la mano (permiso Insertar).
- La pantalla de la **Unidad de disco** cuenta los discos de fluidos (capacidad, uso y tipos).
- Las ranuras de mejora de **Importador, Exportador y demás puertos** y de la **Interfaz** solo aceptan mejoras (límites de RS 2: 4 de velocidad, 1 de cada otra).
- Los cables con **etiqueta de color** conectan con el Monitor de almacenamiento y los bloques de almacenamiento creativos.
- Fuera el *lore* fijo en español: los tooltips de discos de fluidos, disco creativo y llave se traducen.
- El título de la pantalla de los bloques de almacenamiento usa el nombre traducido del bloque.
- Pantallas: ningún texto se solapa ni se sale; los títulos se recortan al ancho de la GUI.
- Los tooltips cortos muestran frases completas (Shift muestra todo).
- El **Relé** vuelve a leer la redstone en cada comprobación, aunque no le llegue una actualización de vecino.
- Textos: Rejilla, Emisor de red, Relé, mayúscula solo al inicio y On/Off en todas las pantallas; los mismos textos para todas las variantes de español.

**2.1.5**
- **Buscador de las Rejillas**: el texto ahora se escribe dentro de su caja (antes empezaba a la izquierda, fuera de ella). Vale para la Rejilla, la de fabricación, la de patrones y la portátil.
- **Gestor de autofabricación**: la lista ya no se sale de su marco, el tooltip de cada patrón muestra un ingrediente por línea con su cantidad («7x Lingote de hierro») y los botones laterales (tipo de vista y modo de búsqueda) responden al clic.
- **Autofabricador**: sus botones laterales (bloqueo, visible en el gestor, prioridad) también responden al clic. Al colocarlo contra una máquina o un inventario (un horno, un cofre, un barril…) mira hacia ella, por cualquier lado; en el suelo o contra un bloque normal mira hacia donde miras tú, en horizontal, en vez de hacia abajo.

**2.1.4**
- **Paneles 100% RS 2**: sin ranuras de mejora ni ranura de entrada visibles y sin el panel lateral. Para meter ítems haz clic con el ítem sobre la rejilla (izquierdo: todo el montón, derecho: uno) o shift + clic desde tu inventario. Las tolvas ya no meten nada en un Panel, como en RS 2.
- La **Rejilla portátil** muestra su disco en una ranura propia y ya no se cuelga (en la 2.1.3 leía una ranura que no existía).
- El **alcance del Transmisor inalámbrico ahora se comprueba de verdad** y en vivo: fuera de su alcance el Panel inalámbrico sigue abierto pero inactivo y vacío, y no deja meter ni sacar nada hasta que vuelvas a entrar. El Monitor de autofabricación inalámbrico no abre si ningún transmisor te alcanza.
- **Mundos de la 2.1.2**: al primer tick, los Paneles pasan al nuevo orden de ranuras; lo que hubiera en la entrada y en las mejoras va a la red (si no cabe, cae junto al Panel). El Panel de crafteo conserva su matriz y sus patrones.
- `Cargo.toml` vuelve a tener `[workspace]` y la versión correcta.

**2.1.3**
- **Transmisor inalámbrico** como en RS 2: su alcance es 16 bloques + 8 por cada **Mejora de alcance** (4 ranuras) y la **Mejora de Rango Creativo** lo hace ilimitado. Su pantalla muestra alcance y estado, y solo acepta mejoras de alcance, una por ranura.
- El **Panel inalámbrico** y el **Monitor de autofabricación inalámbrico** abren la red igual que RS 2: si no hay un transmisor que te cubra, se abre un panel vacío/inactivo (no hay mensaje de rechazo).
- El **Panel inalámbrico creativo** no da alcance por sí mismo: como en RS 2, el alcance ilimitado viene de la Mejora de Rango Creativa en el transmisor.
- En RS 2 el alcance es del transmisor, no del panel.
- **Mejora de toque de seda** y **Mejora de fortuna 1/2/3** se fabrican con un libro encantado, con la receta de RS 2.
- Al alejarte del transmisor el panel sigue abierto (`canMenuStayOpen`), como en RS 2.

**2.1.0**
- Nuevo nombre: **Refined Storage Horizon**, id `refined_storage_horizon` (antes `ayudantes_isla`). Los mundos con la versión anterior pierden los bloques del mod.
- Para Horizon Nightly 2026-11-22 (`f1bb66f`).

**2.0.0**
- Solo Refined Storage 2: fuera los ayudantes de isla.
- El Controlador guarda 32 000 FE; la autofabricación prueba todos los patrones de un mismo ítem.

### ⚠️ Diferencias conocidas con Refined Storage 2

- El Monitor de autofabricación inalámbrico comprueba el alcance al abrirlo y en cada acción, pero no se cierra solo al salir del alcance (queda abierto e inactivo).
- La búsqueda de texto normal mira el nombre y también el id del ítem; `$` busca en el tooltip del cliente.
- El modo exacto del filtro lo tienen las pantallas con botón de modo de filtro; el Detector y la Interfaz no tienen ese botón (el Detector cuenta en exacto solo si una Tarjeta de configuración le copia ese modo). Los filtros de fluidos comparan solo el fluido.
- El Monitor de red inalámbrico abre el Monitor de red colocado en la red (en RS funciona sin bloque). La Rejilla portátil y los objetos inalámbricos no gastan batería.
- La Rejilla de patrones usa ranuras reales para la matriz de fabricación (los ítems se ponen de verdad, como en la Rejilla de fabricación), no ranuras fantasma como RS 2; tampoco tiene los modos de patrón de cortapiedras y mesa de herrería.
- El **+** de JEI solo pasa recetas de fabricación y de cocción (horno, alto horno, ahumador, fogata); otras categorías no tienen transferencia.
- Las barras de desplazamiento usan el sprite del inventario creativo del juego en vez de la textura propia de RS (la política del registro de Horizon no permite texturas de Minecraft en un paquete).

---

## 🇺🇸 English

> No more chests everywhere. Store every item and every fluid on disks, link it all with cable and pull it out from a single grid. Search, craft and automate without moving.

### ✨ Features

| | Block | What it does |
|---|---|---|
| ⚡ | **Controller** | The heart of the network. It has its own energy (any energy mod can charge it; turn it off in *Options > Mods*) and holds 32,000 FE. |
| 🔌 | **Cable** | Connects the network. Comes in 16 colors to keep neighbouring networks apart. |
| 💾 | **Disk Drive and storage blocks** | Item disks (1k to 64k and creative) and fluid disks (64k to 4096k and creative). |
| 🧮 | **Grids** | Storage, crafting, pattern and fluid grids, plus the **Portable Grid** and **Wireless Grid**. |
| 🔁 | **Importer / Exporter / Interface** | Move items between the network and your machines or chests. |
| 🏗️ | **Constructor / Destructor** | Place and break blocks for you. |
| 📦 | **External Storage** | Reads other inventories as part of the network. |
| 🤖 | **Autocrafter** | With its **Manager** and **Monitor**: ask for 64 of something and the network crafts it, trying every pattern for that item. |
| 📡 | **Relay, Network Transmitter and Receiver, Wireless Transmitter** | Take the network far away, or switch it with redstone. |
| 🔒 | **Security Manager** | Cards and per-player permissions. |
| 📊 | **Detector, Storage Monitor, Disk Interface** | Watch amounts and manage disks. |
| 🖥️ | **Network Monitor** (and its wireless version) | Every device on the network with its energy use, priorities and settings, plus the network's energy and storage. |
| ⬆️ | **Upgrades and advancements** | Speed, stack, fortune, silk touch and regulator. |

### 📥 Install

This zip contains the **source code** (no `mod.wasm`, it has to be built for your SDK): build it yourself with the steps below and drop the resulting `.hmod` into your mods folder.

1. Run **Horizon Nightly 2026-12-31** (build `b7fad5b`).
2. Build (see *Build*) and drop the `.hmod` in your Horizon mods folder.
3. Launch the game.

### 🛠️ Build

```sh
cargo horizon-mod build --wasm
```

SDK pinned to `b7fad5b4222906033b3a3621924169e9256b1eee`, API 0.2, Rust 1.99.1.

### 📜 Changelog

**2.6.7**
- **Fixed: the Security Manager did not open its screen** («… is not available yet» on the action bar). Since 2.6.5 it has 18 card slots + 1 Fallback Security Card slot (19), but `menu/gestor_seguridad.json` still declared 9 slots and 6 data slots; Horizon drops the menu of a container whose size differs from its menu type's. It now declares 19 slots and 23 data slots (status, cards, fallback, redstone mode and one per slot). The other blocks with a menu were checked: they all match. `verify.py` now checks that each menu's slots match the code.
- **No Mojang art**: removed `warning.png`, `search.png`, `set.png` and `slot.png` (copies of the game's sprites that RS 3.5.0 ships); the Network Transmitter's warning, the Network Monitor's magnifier and the «Set» checkmark are drawn from the game's own sprites `minecraft:icon/unseen_notification`, `minecraft:icon/search` and `minecraft:icon/checkmark` (`slot.png` was unused).
- No build warnings (unused constants and functions) and GitHub Actions on their Node 24 versions (`checkout@v7`, `setup-python@v7`, `cache@v6`, `upload-artifact@v7`, `download-artifact@v8`).

**2.6.6**
- **More screens as in Refined Storage 3.5.0**:
  - **Disk Drive** and **storage blocks** (`AbstractProgressStorageScreen`, 176 × 223): the «Disks» label at (60, 42), RS's progress bar (18 × 72) at (98, 53) on the Drive and (79, 53) on the blocks (which now use `storage.png`), with the «Stored: x / y (z%)» tooltip, and RS 3.5's **side buttons** outside the panel: redstone mode, filter mode, fuzzy mode, access mode, **priority** (opens the Priority screen; CTRL: insert only, ALT: extract only) and void excess. No more buttons or text inside the panel.
  - **Autocrafter**: the priority button opens RS 3.5's **Priority** screen (it was ±1 per click), in RS's order (lock, priority, visible to the manager) and with its help text.
  - **Relay**: RS 3.5's screen (`generic_filter.png`, 176 × 137, inventory at 55) with the side buttons on the left: redstone mode, pass-through, then energy, security, autocrafting and storage (hidden while passing everything).
  - **Portable Grid**: the disk in the small panel on the left (30 × 26 at −27, 3; slot at −19, 8), the side buttons under it and, with the battery option on, RS's **energy bar** at (171, height − 81) on `portable_grid.png`.
  - **Resource amount screen** (`ResourceAmountScreen`, `resource_amount.png`, 180 × 99) for the **Interface**: right-click a configured slot; +1 / +10 / +64, −1 / −10 / −64, the item, and Cancel / Reset / Set (1 to 64).
  - Side buttons of the **Grid**, **Controller**, **Autocrafter Manager** and **Disk Interface** at RS 3.5's exact place (x = −20, y = 6 + 20 · i).
- **Built for Nightly 2026-12-31 (`b7fad5b`)** with the current `cargo-horizon-mod`: the main `.hmod` records the API it uses, so `cargo horizon-mod fits` (and the Launcher) know which builds it works on (#4). The `.hmod` files with the `-nightly-2026-12-29` and `-nightly-2026-12-27` suffixes are for the previous ones.

**2.6.5**
- **Refined Storage 3.5.0's small screens**, drawn over the block's screen as RS does:
  - **Priority** (`priority.png`, 172 × 92): amount field, +1 / +5 / +10 and −1 / −5 / −10, and Cancel / Reset / Set. Opened by the priority side button of the Disk Drive, storage blocks, External Storage and Autocrafter (CTRL: insert only, ALT: extract only), with RS 3.5's tooltip.
  - **Security Card** (`security_card.png`): a checkbox and a reset button per permission; opened by right-clicking a card in the Security Manager.
  - **Detector**: the amount is typed in its own field (`amount_with_inventory.png`, 176 × 188, with +1 / +10 / +64 and −1 / −10 / −64).
- **Importer, Exporter, Constructor, Destructor and External Storage** use `generic_filter.png` with RS 3.5's Java coordinates; the Detector and External Storage no longer have upgrade slots (as in RS 3.5).
- **Security Manager** as in RS 3.5: 18 card slots plus a Fallback Security Card slot (each accepts only its card), redstone mode (inactive means no protection) and slot hints.
- **Storage Monitor**: left-clicking its front extracts what it shows; inactive by redstone shows nothing; empty-filter and click-to-clear tooltips.
- **Network and Wireless Transmitters** use RS 3.5's screens (title, status line with warning icon, «Inventory») and updated textures.
- 18 × 18 side buttons like RS 3.5's `AbstractBaseScreen.addSideButton`.

**2.6.4**
- **Fluid Grid** and **Fluid Interface**: migrated to the official Refined Storage 3.5.0 panel texture (`generic_filter.png` / `importer.png`), completing the visual migration of **every** screen in the mod (no screen uses a flat `machine_frame` outside fallbacks).

**2.6.3**
- **All remaining screens now use official Refined Storage 3.5.0 (MIT) GUI textures**:
  - **Disk Interface**: uses `disk_interface.png` with exact Java pixel coordinates (filter row at `y = 20`, disk columns at `x = 44 / 116, y = 57`, `IN`/`OUT` labels at `y = 45`, player inventory at `y = 129`, label at `y = 117`) and left side buttons properly offset by `TXS_X`.
  - **Storage Monitor**: uses `storage_monitor.png` with the ghost slot aligned at `(79, 19)` (item at `80, 20`) and the fuzzy / exact side button.
  - **Security Manager**: uses the official RS 9-slot panel texture at `y = 20`, preserving the inline permission editor.
  - **Relay**: uses the official RS panel texture (`generic_filter.png` / `importer.png`) instead of the hand-drawn flat frame.

**2.6.2**
- **Detector**: added the **fuzzy / exact mode** side button (`~` / `=`), matching RS 3.5.0. Counting already respected this mode and it can now be toggled from the screen.
- **Storage Monitor**: added the **fuzzy / exact mode** side button (`~` / `=`) using RS 3.5.0's side button layout and tooltip. In fuzzy mode (default) it counts and inserts by item ID regardless of components (enchantments, damage, etc.); in exact mode only the exact same stack matches.
- **Network Monitor**: now also reports the Storage Monitor's fuzzy mode in device details.

**2.6.1**
- **Fixed: the Network Monitor kicked you from the game** («Connection lost — a mod's payload handler failed (refined_storage_horizon)»). The device list goes from the server to the client as text, and Horizon caps a string in a payload at 4096 bytes: on any network with more than a few devices the reply couldn't be sent and the error ended in a disconnect. The list now goes in pieces and is joined on arrival (the Autocrafting Monitor's too, when it gets long).
- Every payload of the mod is now failure-proof: an item with huge data (a written book, a full shulker box) is left out instead of disconnecting, a network with more item types than fit in one packet is cut, and a payload that arrives at the wrong time or with unknown values is ignored.
- Built for **Nightly fbf1ec3 (December 29)**; the `.hmod` files with the `-nightly-2026-12-27` and `-nightly-2026-12-25` suffixes are for the previous ones.

**2.6.0**
- Compared again with **Refined Storage 3.5.0** (Fabric), screen by screen and mechanic by mechanic (see `GAP_ANALYSIS.md`).
- **Pattern Grid: Stonecutter and Smithing Table modes**, as RS 3.5.0: four pattern type tabs on the right (crafting, processing, stonecutter and smithing). **Stonecutter**: put the input in the slot on the left and choose the result in the list (four a row, with the mouse wheel or the scroll bar). **Smithing**: template, base and addition in their three slots, the result beside them. It encodes stonecutter and smithing patterns that the **Autocrafter** crafts with the game's recipes (data packs included); their tooltip names their type. In these two modes, whatever is left in the other matrix cells goes back to the network.
- **Redstone mode on the Grids** (storage, crafting and pattern grids; the portable one has no network): the first side button, as in RS. With the signal against it the grid is inactive (greyed out, no clicks) and uses no energy.
- **Network Transmitter and Wireless Transmitter with RS 3.5.0's screen**: 176 × 137, the Network Card at the top left (Network Transmitter) or the four Range Upgrades in a panel on the right (Wireless Transmitter), the transmitting icon (an animated antenna) with the status beside it, and the **redstone mode** side button: inactive, the Network Transmitter doesn't link and the Wireless Transmitter gives no range. Own textures with RS's layout.
- **RS 2 battery** (1,000 FE) on the **Wireless Grid**, the **Wireless Autocrafting Monitor**, the **Wireless Network Monitor** and the **Portable Grid**: an energy bar under the item and the line «Energy: … / 1,000 FE»; any energy mod charges them (the Portable Grid also when placed, from any side) and the Portable Grid keeps its energy when broken. **Spending it** (5 FE to open a wireless item and for each insert or extract in the grid) is a new option in *Options › Mods* («Wireless items use their battery (RS 2)»), **off by default** so your items keep working without a charger. The creative ones have no battery.
- Built for **Nightly 32847fd (December 27)**; the `.hmod` with the `-nightly-2026-12-25` suffix is for the previous one.

**2.5.0**
- Thoroughly compared with **Refined Storage 3.5.0** (Fabric): every screen, texture, recipe and mechanic (see `GAP_ANALYSIS.md` on the branch).
- New **Network Monitor** (in 16 colours), RS 3.5.0's: the device list on the left (grouped by type, by category or not at all; filtered by category; sorted by name, energy usage or insert/extract priority; search field) and the details on the right: the «Network» page with the energy (stored, usage per tick, devices) and the storage disks and blocks, or each device's or group's usage, state and settings (redstone, filter, fuzzy, access, priorities, upgrades, Detector mode, transmitter range, patterns…). With RS's original textures and side buttons. RS's recipe and advancement.
- **Wireless Network Monitor** (and creative): Shift + right click on a network block binds it; right click or its key (*Controls*) opens that network's Network Monitor within a Wireless Transmitter's range.
- **Controller** with RS 3.5.0's screen: one centred energy bar (its tooltip reads «Stored: … (…%)», usage and devices) and the **redstone mode** side button (inactive, it gives the network no energy). The device list moved to the Network Monitor, as in RS 3.
- **Separate insert and extract priority**, as RS 3.5.0, on the Disk Drive, storage blocks and External Storage: click changes both, **CTRL + click** only insert, **ALT + click** only extract. The network inserts by one and extracts by the other. Older worlds use their priority for both.
- **Grids**: the view type has RS 3.5.0's four (All, Autocraftable, Not autocraftable and **Stored**); «Not autocraftable» no longer shows autocraftable ones too.
- **RS 2 energy usage** (optional, *Options › Mods*): the Controller spends RS 3.5.0's per-tick usage of every device (Grid 10, Disk Drive 10 + 4 per disk, upgrades…). Off by default so the networks in your worlds stay as they are.
- Built for **Nightly 32847fd (December 27)**.

**2.4.3**
- Built for **Nightly 32847fd (December 27)**, the current game: blocks drop again when broken. The `.hmod` without a suffix is for that Nightly; the `-nightly-2026-12-25` one is for the previous.

**2.4.2**
- **Screens like RS 2**:
  - **Autocrafting Monitor**: rebuilt like RS 2's: task list on the left (with its percentage), the chosen task's resources as cells on the right (Scheduled / Processing / Crafting, with their colours), «Cancel» and «Cancel all» buttons and no inventory. A task is always selected while there is one.
  - **Disk Interface**: filter row on top, «In» and «Out» columns of 3 discs with the arrow between them, and the redstone, transfer, filter and fuzzy buttons outside on the left, like RS 2. Discs in the old extra slots move to the visible ones by themselves.
  - **Autocrafter**: «Edit» right after the name and the chain state on the right («Not chained», «Chained»…), without the empty band before the inventory.
  - **Pattern Grid**: the type tabs (crafting table and furnace) on the right, one under the other, the chosen one lit.
  - **Interface**: no «Exporting» label, like RS 2.

**2.4.1**
- **Autocrafting survives leaving the world**: running jobs are always saved in the Grid that started them and resume when you come back (before, if nothing else changed, the queue wasn't saved and was lost on rejoin).
- **Autocrafter**: on the floor or against a wall it stands upright, top up; against a furnace, chest or other machine it turns its top toward it to feed it, as in RS 2.
- **Disk Drive**: discs show their colors again; light is taken correctly from the block in front.
- **Disk Interface**: the status text no longer overlaps «Filter».
- **Pattern Grid (processing)**: the clear button moves right of the outputs, as in RS 2, instead of sitting on top of them.
- **Controller**: as in RS 2, its item shows the energy bar and keeps its energy when broken and placed again (the creative one is always full).
- **Grid**: each resource's tooltip is RS 2's («64 total», «Click / CTRL + click to autocraft») and the search tooltip explains `@`, `#` and `$` like RS 2.
- **Disk Drive**: the capacity bar reads «Stored: 468 / 65,536 (0%)» like RS 2.
- **Settings**: removed the «Require energy» option; the network always uses energy and any energy mod charges it with FE.

**2.4.0**
- **Low-energy Controller**: the nearly-off (red) and nearly-on (orange) textures were only RS's glowing layer with transparent holes, so in game the block looked like a glass frame. They now have the controller under them, as in RS 2.
- **Disk Drive**: discs showed up black; they now take the light of the block in front and show their texture.
- **Interface**: the upgrade side panel is drawn whole, with its four slots.
- **Autocrafter**: placed like a furnace (upright, facing you) instead of lying towards the player.
- **Silicon works with Energized Power**: this mod's Silicon is in the common `c:silicon` tag and RS's recipes take `#c:silicon`, so either silicon works in both mods' recipes.
- **Take discs apart** as in RS 2: Shift + right click in the air with an empty disc leaves the storage part in your hand and gives you the Disk Housing.

**2.3.1**
- **Exact / fuzzy filters** like RS 2's fuzzy mode: the Importer, Exporter, Constructor, Destructor and External Storage get a new side button (`~` fuzzy / `=` exact); on the Disk Drive, storage blocks, Disk Interface and the Grid with import / export, right click the filter mode button (whitelist / blacklist), which shows a `=` in exact mode (lit on the Grid). In exact mode each entry only accepts its very stack (enchantments, damage, name, etc.); in fuzzy mode only the item counts. Worlds and filters saved before stay fuzzy, as until now; old entries (no stack on file) accept any stack of their item in both modes. The Configuration Card copies the mode and stacks too.
- **JEI Horizon**: **Shift + "+"** (max transfer) fills the Crafting Grid with as many full sets as the network and the inventory give, up to each item's stack size; it never leaves half sets.
- **Partial tag search** like RS 2: `#ingot` finds any item with a tag whose name contains it (`c:ingots/iron`, `c:ingots`…), block tags of a block item and fluid tags included.
- Credits: the author is now credited as **Dinorap4009** (also credited before as ckris Gamer / Dinorap): the same person as the GitHub account redere1234.
- Cleanup: no compiler warnings (`ACCESS_BOTH` is now used).

**2.3.0**
- Built for **Horizon Nightly 2026-12-25** (`0342a42`, Minecraft 26.4.1).
- **RS 2 Grid search**: `&&` (and), `||` (or), `!` (not) and parentheses; words side by side are joined with AND. `@mod` searches the mod, `#tag` a tag (`#logs`, `#c:ingots`), `$text` the tooltip, and `>64`, `>=`, `<`, `<=`, `=` compare the amount (`<=1k`). Quoted text is one word. A query that doesn't parse turns red and is searched as plain text; search history with Up / Down (up to 50).
- **JEI Horizon**: a recipe's **+** button moves it into the Crafting Grid and the Pattern Grid (from the network first, else from the inventory). In the Pattern Grid a furnace, blast furnace, smoker or campfire recipe switches to processing mode with its result as the output.
- **Wireless Autocrafting Monitor**: checks the transmitter's range on every action, like the Wireless Grid; out of range it cancels nothing.
- **External Storage**: its access mode (insert only / extract only) is enforced by the connected inventory itself through the SDK adapters (`InsertionOnly` / `ExtractionOnly`), fluids included; the tanks all of a network's External Storages reach act as one handler (`CombinedResourceHandler`), by priority.
- **Importer**: walks only the slots that hold something and only extracts from its target; **Exporter** and **Interface** only insert into it. All three also work with blocks that only expose an inventory on the face touching the port.
- **Energy**: the Controller is read through the 64-bit energy capability (`ENERGY_LONG`).
- Fixed: what the Importer takes out and the network refuses, if the target won't take it back, drops instead of being lost; what the Exporter or Interface take from the network and the target refuses goes back to the network or drops.
- Fixed: the small tank of Fluid Grids and Fluid Interfaces no longer loses fluid when the network takes less than expected, nor makes fluid from nothing when filled from the network.
- Fixed: the target face a port uses no longer stays set for the next port.
- Grid amounts as in RS 2: 1.2K, 64K, 3M (capital K).
- Includes the 2.1.9 texture fix (scrollbars draw the game's own sprite).
- (The External Storage, port, energy and fluid changes were 2.2.0, which was never published.)

**2.1.9**
- **Textures**: removed `scrollbar.png` and `scrollbar_disabled.png` (copies of Minecraft's own textures, which the registry policy doesn't allow in a package) and erased the same knob from `icons.png`. Scrollbars now draw the game's own `container/creative_inventory/scroller` (and `scroller_disabled`) sprite. No other changes.

**2.1.8**
- Built for **Horizon Nightly 2026-12-20** (`c666da0`). Adapted to the SDK changes (screen slots, container facing and placement angles). No feature changes.

**2.1.7**
- **Grids**: Shift + click on an item in the player inventory inserts the whole stack into the network again (Grid, Crafting Grid, Pattern Grid, Portable and Wireless Grid), as in RS 2; what doesn't fit stays in the slot. Since 2.1.4 it did nothing because the input slot is hidden.
- **Fluid Grid**: Shift + click on a water or lava bucket in the inventory stores the fluid in the network and leaves the empty bucket.

**2.1.6**
- Built for **Horizon Nightly 2026-12-13** (`7ec3f5b`).
- **Disk Interface**: fluid discs take the fluid path and the filter finds any entry that passes (items and fluids).
- **Storage Blocks**: the block item carries its disc and each block makes its disc only once (no more duplicated discs).
- **Security**: the Open permission is checked on every network block screen; Insert/Extract on the Storage Monitor and with fluid buckets; Build when a player breaks a network block.
- **Storage Monitor**: right-clicking it with the shown item inserts the held stack (Insert permission).
- The **Disk Drive** screen counts fluid discs (capacity, usage and types).
- Upgrade slots of the **Importer, Exporter and other ports** and the **Interface** take only upgrades (RS 2 limits: 4 speed, 1 of each other).
- **Coloured cable tags** connect to the Storage Monitor and creative storage blocks.
- Hard-coded Spanish item lore removed: fluid disc, creative disc and wrench tooltips are translated.
- The storage block screen title uses the block's translated name.
- Screens: no overlapping or overflowing texts; titles are trimmed to the GUI width.
- Short tooltips show whole sentences (Shift shows everything).
- The **Relay** re-reads redstone on every check, even without a neighbour update.
- Spanish texts: Rejilla, Emisor de red, Relé, sentence case and On/Off everywhere; the same texts for every Spanish variant.

**2.1.5**
- **Grid search field**: the text is now drawn inside its box (it used to start to the left of it). Covers the Grid, Crafting Grid, Pattern Grid and Portable Grid.
- **Autocrafter Manager**: the list no longer spills over its frame, each pattern's tooltip shows one ingredient per line with its count ("7x Iron Ingot"), and the side buttons (view type and search mode) respond to clicks.
- **Autocrafter**: its side buttons (lock mode, visible in the manager, priority) respond to clicks too. Placed against a machine or inventory (a furnace, chest, barrel...) it faces it, on any side; on the floor or against a plain block it faces where you look, horizontally, instead of down.

**2.1.4**
- **Grids 100% RS 2**: no visible upgrade or input slots and no side panel. Insert by clicking the grid with an item (left: the whole stack, right: one) or shift-clicking from your inventory. Hoppers no longer feed a Grid, as in RS 2.
- The **Portable Grid** shows its disk in its own slot and no longer crashes (2.1.3 read a slot that didn't exist).
- The **Wireless Transmitter's range is now really checked**, live: out of range the Wireless Grid stays open but inactive and empty, and takes or gives nothing until you walk back. The Wireless Autocrafting Monitor won't open if no transmitter reaches you.
- **2.1.2 worlds**: on their first tick, Grids move to the new slot order; whatever was in the input and upgrade slots goes to the network (if it doesn't fit, it drops by the Grid). The Crafting Grid keeps its matrix and patterns.
- `Cargo.toml` has its `[workspace]` back and the right version.

**2.1.3**
- **Wireless Transmitter** as in RS 2: its range is 16 blocks + 8 per **Range Upgrade** (4 slots), and the **Creative Range Upgrade** makes it unlimited. Its screen shows range and status, and only takes range upgrades, one per slot.
- The **Wireless Grid** and **Wireless Autocrafting Monitor** open the network as in RS 2: if no transmitter covers you, an empty/inactive grid opens (no rejection message).
- The **Creative Wireless Grid** does not provide range by itself: as in RS 2, unlimited range comes from the Creative Range Upgrade in the transmitter.
- In RS 2 the range belongs to the transmitter, not the grid.
- **Silk Touch Upgrade** and **Fortune Upgrade 1/2/3** are crafted with an enchanted book, with RS 2's recipe.
- Walking away from the transmitter keeps the grid open (`canMenuStayOpen`), as in RS 2.

**2.1.0**
- New name: **Refined Storage Horizon**, id `refined_storage_horizon` (was `ayudantes_isla`). Worlds from the previous version lose the mod's blocks.
- Built for Horizon Nightly 2026-11-22 (`f1bb66f`).

**2.0.0**
- Refined Storage 2 only: the island helpers are gone.
- The Controller holds 32,000 FE; autocrafting tries every pattern for the same item.

### ⚠️ Known differences from Refined Storage 2

- The Wireless Autocrafting Monitor checks the range when it opens and on every action, but doesn't close itself when you leave the range (it stays open and inactive).
- Plain text search matches the item's name and also its id; `$` searches the client tooltip.
- Exact filter mode is on the screens with a filter mode button; the Detector and the Interface have no such button (the Detector counts exactly only if a Configuration Card copies that mode to it). Fluid filters compare the fluid only.
- The Wireless Network Monitor opens the Network Monitor placed on the network (RS's works without a block). The Portable Grid and wireless items use no battery.
- The Pattern Grid uses real slots for its crafting matrix (items really go in, as in the Crafting Grid), not RS 2's ghost slots; it also lacks the stonecutter and smithing table pattern modes.
- JEI's **+** only moves crafting and cooking recipes (furnace, blast furnace, smoker, campfire); other categories have no transfer.
- Scrollbars use the game's creative inventory sprite instead of RS's own texture (the Horizon registry policy doesn't allow Minecraft textures in a package).

---

<p align="center">
  Hecho por / Made by <b>Dinorap4009</b> · <a href="https://github.com/redere1234">@redere1234</a><br>
  <sub>Dinorap4009 (antes también acreditado como ckris Gamer / Dinorap) es la misma persona que la cuenta de GitHub redere1234, que mantiene este port.<br>
  Dinorap4009 (also credited before as ckris Gamer / Dinorap) is the same person as the GitHub account redere1234, which maintains this port.</sub><br>
  <sub>Basado en / Based on Refined Storage 2 © Refined Mods (MIT). No afiliado a Refined Mods / Not affiliated with Refined Mods. Ver / See <a href="LICENSE_REFINED_STORAGE.md">LICENSE_REFINED_STORAGE.md</a>.</sub>
</p>
