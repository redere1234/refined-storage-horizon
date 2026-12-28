# Análisis de diferencias: Refined Storage Horizon 2.4.3 → 2.5.0 frente a Refined Storage (Fabric) 3.5.0

Base comparada:
- **Original**: `refinedstorage-fabric-3.5.0-ef5c971c2a64.jar` (subido por el usuario). Se extrajeron `assets/` (texturas de GUI, sprites, lang en/es, modelos, blockstates), `data/` (recetas, botín, logros, etiquetas) y se descompilaron con CFR 0.152 las clases `com.refinedmods.refinedstorage.*` (1.669 clases), en especial `Config`, `DefaultEnergyUsage`, `*Screen`, `*SideButtonWidget`, `networking.NetworkMonitor*`, `controller.*`, `grid.*`, `storage.*Variant`.
- **Port**: repositorio `redere1234/refined-storage-horizon` en 39e10db (v2.4.3), ~19.000 líneas en `src/*.rs`, 3.491 ficheros de assets/data.

Leyenda de estado: **completo** · **parcial** · **falta** · **distinto** (existe pero se comporta o se ve diferente). «2.5.0 ✔» = cambiado en esta versión.

---

## 1. Bloques y objetos (registros)

Comparando todas las claves `block.*`/`item.*` de `en_us.json` del original (165) con las del port (por nombre inglés):

| Original (RS 3.5.0) | Port (id) | Estado |
|---|---|---|
| Cable (16 colores) | `cable_red[_color]` | completo |
| Controller / Creative Controller (16 c.) | `controlador_red`, `controlador_creativo` | completo (GUI: ver §2) |
| Disk Drive | `drive_almacen` | completo |
| Machine Casing, Quartz Enriched Iron/Copper, Silicon, Processor Binding, procesadores (crudos y cocidos) | `carcasa_maquina`, `hierro_enriquecido`, `cobre_enriquecido`, `silicio`, `aglutinante_procesador`, `procesador_*` | completo |
| 1k–64k Storage Part/Disk/Block, Creative Storage Disk/Block | `pieza_almacen_*`, `disco_*`, `bloque_almacen_*` | completo (capacidades 1024/4096/16384/65536 = `ItemStorageVariant`) |
| 64B–4096B Fluid Storage Part/Disk/Block, creativos | `*_fluido_*` | completo (64.000 mB… = `FluidStorageVariant`) |
| Storage Housing, Construction/Destruction Core | `carcasa_disco`, `nucleo_*` | completo |
| Grid, Crafting Grid, Pattern Grid (16 c.) | `panel_almacen_1`, `panel_crafteo`, `panel_patrones` | parcial (ver §2/§3) |
| Importer, Exporter, External Storage, Constructor, Destructor (16 c., gris por defecto) | `importador`, `exportador`, `almacenamiento_externo`, `constructor_red`, `destructor_red` | completo |
| Interface | `interfaz_red` (+ `interfaz_fluidos`, extra del port) | completo |
| Detector (16 c.) | `detector_red` | completo |
| Wireless Transmitter (16 c.) | `transmisor_red` | completo |
| Network Transmitter / Receiver (16 c.), Network Card | `emisor_red`, `receptor_red`, `tarjeta_red` | completo |
| Relay (16 c.) | `relay_red` | completo |
| Security Manager (16 c.), Security Card, Fallback Security Card | `gestor_seguridad`, `tarjeta_seguridad*` | completo |
| Disk Interface (16 c.) | `interfaz_discos` | completo |
| Storage Monitor | `monitor_almacen` | completo |
| Portable Grid / Creative Portable Grid | `panel_portatil[_creativo]` | parcial (sin energía propia, ver §4) |
| Autocrafter, Autocrafter Manager, Autocrafting Monitor (16 c.) | `autocrafteador`, `gestor_autocrafteo`, `monitor_crafteo` | completo |
| Wireless Grid / Creative, Wireless Autocrafting Monitor / Creative | `terminal_inalambrico[_creativo]`, `monitor_crafteo_inalambrico[_creativo]` | parcial (sin batería, ver §4) |
| Upgrade, Speed, Stack, Silk Touch, Fortune I-III, Regulator, Range, Creative Range, Autocrafting Upgrade | `mejora_*` | completo |
| Wrench, Configuration Card, Pattern | `llave_inglesa`, `tarjeta_configuracion`, `patron*` | completo |
| **Network Monitor (16 colores)** — nuevo en RS 3.x | `monitor_red[_color]` | **falta → 2.5.0 ✔** |
| **Wireless Network Monitor / Creative** | `monitor_red_inalambrico[_creativo]` | **falta → 2.5.0 ✔** (necesita un Monitor de red en la red, ver §6) |
| Debug Stick | — | falta (herramienta de desarrollo; no se porta a propósito) |

Recetas: el original tiene 102 recetas base (+ tintes); el port 443 ficheros, con todas las base. Añadidas en 2.5.0: `monitor_red` (PCG/EMG/PCG con Procesador mejorado, comparador, cristal, hierro enriquecido y Carcasa de máquina, como RS), sus 16 tintes y `monitor_red_inalambrico` (EPE/EME/EAE). Logro nuevo `rs/vista_red` («Network overview» de RS). Botín: los 16 Monitores de red se sueltan a sí mismos.

## 2. Interfaces (GUI) — texturas y disposición

Se compararon píxel a píxel las texturas de `textures/gui` del original con `textures/gui/rs` del port:

| Pantalla | Textura | Estado |
|---|---|---|
| Grid / Crafting Grid / Pattern Grid | `grid.png`, `crafting_grid.png`, `pattern_grid.png` | idénticas al original; disposición igual |
| Disk Drive, Storage Block | `disk_drive.png`, `storage.png` | idénticas |
| Importer/Exporter/Constructor/Destructor/External Storage/Detector | `generic_filter.png` (= `importer.png`) | idéntica |
| Interface | `interface.png` | idéntica |
| Autocrafter Manager, Autocrafting Monitor, preview | `autocrafter_manager.png`, `autocrafting_monitor.png`, `autocrafting_preview` | idénticas |
| **Controller** | `controller.png` | **distinto → 2.5.0 ✔**: el port usaba la textura antigua de RS 2.0 (194 × 181, celdas de dispositivos 2 × 2). RS 3.5.0 usa 176 × 189 con una sola barra de energía (`ProgressBarWidget` 18 × 72 en 79,19), inventario en y 107 (etiqueta en 94) y botón lateral de **modo redstone**. Rehecho igual; la lista de dispositivos pasó al Monitor de red, como en RS 3.x. |
| **Network Monitor** | `network_monitor.png` + `sprites/network_monitor/devices.png` | **falta → 2.5.0 ✔** (ver §6) |
| Grid: botones laterales | — | parcial: RS 3.5.0 tiene redstone, tipo de vista (4 valores), tipo de recurso, dirección, tipo de orden, búsqueda autoseleccionada y sincronización (JEI). El port tiene vista, orden, dirección, recurso, modo de búsqueda y tamaño. **2.5.0 ✔**: el tipo de vista tiene los 4 de RS (Todo / Autofabricable / No autofabricable / **Almacenado**); antes «No autofabricable» mostraba todo lo almacenado. Faltan redstone y sincronización en las Rejillas. |
| Pattern Grid: modos Cortapiedras y Mesa de herrería | `sprites/pattern_grid/stonecutter.png`, `smithing_table.png` | falta (el port solo tiene Fabricación y Procesado) |
| Pattern Grid: matriz fantasma | — | distinto (el port usa ranuras reales; documentado) |
| Barras de desplazamiento | `sprites/widget/scrollbar*.png` | distinto a propósito (la política del registro de Horizon no deja empaquetar texturas de Minecraft; se usa el sprite del juego) |
| Priority / Resource amount / Security card / Wireless & Network transmitter / Storage monitor / Portable grid | `priority.png`, `resource_amount.png`, `security_card.png`, … | distinto: el port dibuja esas pantallas con su propio marco (fills) en lugar de la textura RS; contenido equivalente. No cambiado en 2.5.0. |

## 3. Mecánicas

| Mecánica | RS 3.5.0 | Port 2.4.3 | Estado |
|---|---|---|---|
| Energía por dispositivo | `DefaultEnergyUsage` por tick (Rejilla 10, Rejilla de fabricación/patrones 14, Unidad de disco 10 + 4/disco, Interfaz de discos 6 + 4/disco, Importador/Exportador/Detector 2, Interfaz 4, Almacenamiento externo 6, Constructor/Destructor 3, Monitor de almacenamiento 4, Receptor 8, Emisor 32, Gestor de seguridad 16 (+2/tarjeta, +4 respaldo), Relé 8 + 8, Autofabricador 4 + 2/patrón, Gestor y Monitor de autofabricación 16, Monitor de red 10, Transmisor inalámbrico 16; bloques de almacenamiento 2–16; mejoras: velocidad 4, pila 16, fortuna 10/12/14, seda 16, regulador 16, alcance 8, autofabricación 8) | coste propio por segundo, mucho menor (Rejilla 2/s, Unidad 4/s…) | **distinto → 2.5.0 ✔ (opcional)**: nueva opción *Opciones › Mods › «Consumo de energía de RS 2»* (desactivada por defecto para no apagar redes de mundos existentes): con ella el Controlador paga exactamente el consumo por tick de RS 3.5.0 × 20 cada segundo. El Monitor de red muestra siempre el consumo RS por tick. |
| Capacidad del Controlador | 4.000 FE | 32.000 FE | distinto (decisión del port, se mantiene) |
| Modo redstone del Controlador | sí | no | **falta → 2.5.0 ✔** |
| Prioridad de almacenamiento | **inserción y extracción por separado** (clic: ambas; CTRL+clic: inserción; ALT+clic: extracción) | una sola prioridad | **distinto → 2.5.0 ✔**: Unidad de disco, bloques de almacenamiento y Almacenamiento externo guardan `rs_prio_meter` / `rs_prio_sacar`; la red mete por la prioridad de inserción y saca por la de extracción. Los mundos antiguos usan su prioridad única para las dos. La Tarjeta de configuración copia las tres. |
| Filtros lista blanca/negra, difuso/exacto | sí | sí | completo |
| Modos de acceso, «vaciar excedente» | sí | sí | completo |
| Modo redstone de puertos y almacenamiento | sí | sí | completo |
| Exportador: modos de reparto | por defecto / round robin / aleatorio | igual | completo |
| Constructor (soltar), Destructor (recoger) | sí | sí | completo |
| Mejoras velocidad/pila/fortuna/seda/regulador/autofabricación | sí | sí (límites RS: 4 velocidad, 1 de cada) | completo |
| Transmisor inalámbrico: 16 + 8 por mejora, creativa infinita | sí | sí | completo |
| Detector debajo/igual/encima | sí | sí (sin botón de modo de filtro) | parcial |
| Autofabricación: patrones de fabricación y procesado, bloqueo (6 modos), encadenado, prioridad, visible en gestor | sí | sí | completo |
| Autofabricación: patrones de cortapiedras y herrería | sí | no | falta |
| Vista previa de autofabricación (lista y árbol) | sí | sí | completo |
| Búsqueda de Rejilla `@mod`, `#tag`, `$tooltip`, `&&`, `||`, `!`, comparadores de cantidad, historial | sí | sí | completo |
| Rejilla: sincronización con JEI (off/on/bidireccional) | sí | no | falta |
| Rejilla de fabricación: limpiar matriz / transferir | sí | sí | completo |
| Monitor de almacenamiento (clic izq. saca pila, Mayús saca 1, clic der. mete, doble clic mete todo) | sí | sí | completo |
| Tarjetas de seguridad (permisos por jugador, respaldo) | sí | sí | completo |
| Relé (paso directo, energía/seguridad/almacenamiento/autofabricación) | sí | sí | completo |
| Tarjeta de red / Emisor / Receptor | sí | sí | completo |
| Rejilla portátil y objetos inalámbricos con batería (1.000 FE, 5 por abrir/meter/sacar) | sí | no (no gastan energía) | falta |
| Tarjeta de configuración | sí | sí | completo |
| Llave inglesa (girar, Mayús desmontar) | sí | sí | completo |

## 4. Lo que queda pendiente (con motivo)

1. **Modos Cortapiedras y Mesa de herrería de la Rejilla de patrones** y sus patrones: requieren leer recetas de cortapiedras/herrería desde el SDK y una pantalla nueva; trabajo grande, no abordado en esta versión.
2. **Batería de la Rejilla portátil y de los objetos inalámbricos**: el SDK necesita una capacidad de energía en el objeto (cargarlo desde otros mods); sin probar el SDK de la 32847fd con objetos cargables, se deja como está.
3. **Sincronización de búsqueda con JEI** y **botón de redstone en las Rejillas**.
4. **Pantallas con marco propio** (Prioridad, Cantidad, Tarjeta de seguridad, Transmisores, Monitor de almacenamiento, Rejilla portátil): funcionan, pero no usan la textura exacta de RS.
5. **Monitor de red inalámbrico**: en RS funciona sin bloque; en el port abre el Monitor de red de la red (hace falta uno colocado), igual que el Monitor de autofabricación inalámbrico del port.
6. Debug Stick (solo para desarrollo).

## 5. Compatibilidad de guardados

- No se renombró ningún id. Los ids nuevos (`monitor_red*`) no chocan con ninguno existente.
- La prioridad antigua `rs_prioridad` sigue leyéndose y vale para inserción y extracción hasta que se cambie una de las dos.
- Los datos de menú de Unidad de disco, bloques de almacenamiento, puertos, Interfaz y Controlador crecen (13/13/20/20/21 ranuras de datos); no se guardan en el mundo.
- La opción de energía RS 2 está desactivada por defecto: una red de un mundo existente gasta lo mismo que en 2.4.3.

## 6. El Monitor de red del port (2.5.0)

- Bloque en 16 colores (`monitor_red`, azul claro por defecto), plantilla `minecraft:furnace` con `facing × active` y texturas de RS 3.5.0 (frente con el recorte de cada color aplanado, como el resto del port).
- Pantalla con las texturas originales `network_monitor.png` (193 de ancho, estirada a 7 filas) y `devices.png` (91 de ancho, a su izquierda; el port estira su centro liso 40 px más para que nombres como «Controlador» o «Unidad de disco» se lean enteros); botones laterales de RS: **tipo de grupo** (tipo de dispositivo / categoría / ninguno), **tipo de vista** (todo / una de las 8 categorías), **dirección** y **tipo de orden** (nombre / uso de energía / prioridad de inserción / de extracción), con los sprites de RS.
- Lista: primera fila «Red» (energía almacenada/capacidad, uso por tick, dispositivos; discos y bloques de almacenamiento con su uso); grupos desplegables con la flecha, cada dispositivo con su icono; búsqueda por nombre (la página «Red» se oculta al buscar, como en RS).
- Detalles: cabecera «Uso de energía por tick: N» y Activo/Inactivo; posición, prioridades, modo redstone, modo de filtro, difuso, acceso, vaciar excedente, reparto, soltar/recoger, modo/cantidad/señal del Detector, alcance del Transmisor, estado y receptor del Emisor, tarjetas del Gestor de seguridad, patrones/bloqueo/visibilidad del Autofabricador, modo y discos de la Interfaz de discos, paso del Relé, mejoras y uso de discos.
- Categorías como `AbstractModInitializer` de RS: Red (Controlador, Cable, Relé), Almacenamiento (Unidad de disco, bloques, Almacenamiento externo), Vigilancia (Detector, Monitor de almacenamiento, Monitor de red), Entrada y salida (Importador, Exportador, Interfaz, Constructor, Destructor, Interfaz de discos), Inalámbrico (Transmisor inalámbrico, Emisor, Receptor), Autofabricación (Autofabricador, Gestor, Monitor, Rejilla de patrones), Seguridad, Otros (Rejillas).
- El servidor solo calcula la lista mientras alguien mira la pantalla (cada 10 ticks), con un máximo de 512 dispositivos.
- Diferencias: los ajustes de grupo/vista/orden se recuerdan por sesión en el cliente (RS los guarda en la configuración); el texto largo se recorta en vez de desplazarse (TextMarquee); la selección no se sincroniza entre jugadores.
