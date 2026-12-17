# Auditoría comparativa: Refined Storage Horizon y Refined Storage 2

**Fecha:** 17 de diciembre de 2026<br>
**Rama de trabajo:** `arena/a6190e70-refined-storage-horizon`<br>
**Commit de implementación validado en CI:** `b4cd503`<br>
**Horizon (base comparada):** 2.1.7, commit `e0aebbda`<br>
**Referencia:** `refinedmods/refinedstorage2`, `develop` en `d33a173017a1b518afa67524ba920d5833bdbabf` (14 de octubre de 2026). El sitio oficial consultado muestra Refined Storage 3.2.1, publicada el 7 de junio de 2026.

> Los números 2.1.7 y 3.2.1 pertenecen a proyectos y ciclos distintos: no son versiones equivalentes ni sirven por sí solos para medir cuánto “atrás” está Horizon. Esta auditoría compara funciones y comportamiento documentados, no números de versión.

## Resumen ejecutivo

Horizon ya incluye una implementación amplia del núcleo: redes y cables de colores, discos y almacenamiento de ítems y fluidos, rejillas, puertos, autocrafteo, Relay, seguridad, dispositivos inalámbricos, mejoras y varias interfaces de gestión. También están implementados varios detalles recientes de RS 2, como prioridades de autocrafters, cadenas, filtros de vista/búsqueda del Gestor y la previsualización de autocrafteo con vista de árbol, cantidad máxima y notificación.

Las brechas más importantes no son “faltan todos estos bloques”, sino **diferencias de semántica o funciones concretas**. En esta rama están implementadas la seguridad fail-closed, las prioridades de almacenamiento, los coproductos de autocrafteo y los patrones de procesamiento mixtos de ítems/fluidos. GitHub Actions compiló el mod, ejecutó las pruebas Rust y verificó el `.hmod` en `b4cd503`; lo que falta de esta etapa es probar el ciclo de transferencia con máquinas dentro del juego. Después, las brechas de mayor alcance son alternativas de ingredientes/tipos de receta y conectividad inalámbrica entre dimensiones. Mejoras de almacenamiento y de la Rejilla ampliarían la paridad, pero son menos urgentes.

### Estado de trabajo en esta rama

- **Implementado y validado en CI:** seguridad fail-closed y combinación de gestores; prioridades separadas con compatibilidad de guardados/tarjetas antiguas; coproductos en patrones de procesamiento y planificador; modo de bloqueo «esperar todos los resultados»; patrones mixtos y fluid-only para autocrafting de procesamiento, con stock de fluidos extraíbles en el planificador/preview.
- **Cobertura aún pendiente:** la prueba nueva verifica codificación/lectura de patrones y planificación de ítems/fluidos, no el ciclo completo de alimentar y vaciar una máquina real. La ejecución dentro del juego sigue pendiente.
- **Otras brechas pendientes:** alternativas por tags/fuzzy en patrones, stonecutter y mesa de herrería, enlace de redes entre dimensiones, Monitor de fluidos/autocrafteo, upgrades de discos, fuzzy mode de filtros y las brechas de Grid/herramientas restantes.
- Las integraciones opcionales (JEI/REI/EMI, Mekanism, Quartz Arsenal, Curios/Trinkets) siguen **fuera del núcleo requerido**.

## Hallazgos priorizados

### P0 — Seguridad: corregida y validada en CI; falta prueba en juego

1. Una red con Gestor(es) de seguridad y sin tarjeta aplicable ahora **deniega**; redes sin gestores siguen abiertas.
2. `decide_managers()` evalúa primero las reglas personales de todos los gestores: cualquier denegación prevalece y una concesión basta solo si no hay denegación. Si ningún gestor tiene regla personal aplicable, se evalúan los fallbacks con la misma precedencia. El orden de recorrido ya no decide el resultado.
3. `permitted()` consulta `ServerHost::operator_level(uuid)` y da bypass a niveles mayores que cero, según la API de Horizon.

**Estado:** implementado en `src/rs2.rs`; se actualizaron las aserciones de `src/fase3_tests.rs` para falta de tarjetas, varios gestores/fallbacks y niveles de operador. En el workflow [49989214516](https://github.com/redere1234/refined-storage-horizon/actions/runs/49989214516), el build, `cargo test --all-targets` y `cargo horizon-mod check` pasaron en `b4cd503`.<br>
**Pendiente:** confirmar en juego la política de denegación prioritaria y el bypass de operadores.

### P1 — Autocrafteo: patrones mixtos de procesamiento implementados; quedan alternativas y tipos de receta

- **Ítems + fluidos:** los patrones de procesamiento serializan entradas/salidas de ítems y cantidades de fluidos; también admiten recetas fluid-only con icono de cubo. El planificador usa claves `fluid:<id>` y stock extraíble, y la previsualización/solicitud de autocrafteo incluye los resultados fluidos.
- **Transferencia a máquinas:** `craft_one` extrae los fluidos requeridos, alimenta la capacidad de la máquina y conserva solo el remanente que la capacidad rechazó para reintentar; al vencer el timeout, devuelve ese remanente al almacenamiento. También recoge salidas fluidas. La revisión del flujo no encontró una segunda inserción de la misma cantidad aceptada. Sin embargo, la prueba actual cubre codificación/lectura y planificación, no una máquina con capacidad fluida de extremo a extremo.
- **Coproductos de patrones de procesamiento:** el codificador conserva las salidas declaradas, el disco de patrones las persiste, la Rejilla las marca como fabricables y el planificador consume coproductos al construir recetas. El autocrafter espera el conjunto declarado; compilación y pruebas Rust pasaron en CI.
- **Bloqueo «hasta recibir todos los resultados»:** implementado; la cabeza de la cadena bloquea nuevas inserciones de procesamiento hasta recibir cada salida declarada. La compilación y pruebas Rust pasaron en CI.
- **No se encontraron alternativas de ingredientes por tag.** El patrón local guarda un ítem concreto por entrada; RS 2 permite alternativas, incluidos tags de Minecraft, y fuzzy mode en patrones.
- **La Rejilla de patrones no codifica piedra/cortador ni mesa de herrería.** La codificación local resuelve recetas de crafteo y patrones de procesamiento; RS 2 documenta ambos tipos adicionales.

**Evidencia local:** `src/autocraft.rs` (serialización, planificación, transferencia y bloqueo), `src/fluidos.rs` (stock y operaciones de fluidos), `src/almacen.rs` (preview/solicitud) y `src/ext_tests.rs` (codificación/lectura/planificación mixta).<br>
**Pendiente:** prueba de juego de una máquina fluida real; añadir alternativas de ingredientes y tipos de receta adicionales.

### P1 — Emisor/Receptor: no enlazan redes entre dimensiones

El Emisor descarta la tarjeta cuando apunta a otra dimensión (`other_dim`) y muestra ese estado como error. La documentación de RS 2 dice que el transmisor puede operar tanto en la dimensión actual como entre dimensiones. El comentario local que afirma que RS 2 solo enlaza dentro de una dimensión contradice la referencia consultada.

**Evidencia local:** `src/rs2.rs:159–166`.<br>
**Recomendación:** confirmar las capacidades del SDK de Horizon para localizar/consultar receptores en otra dimensión; si están disponibles, implementar y probar reconexión y chunks descargados. Si no, documentarlo como limitación de plataforma.

### P1 — Monitor de almacenamiento: solo cubre el caso básico de ítems

El monitor local configura un `ItemStack`, enseña la cantidad de ítems y permite sacar 1 o 64; también inserta el ítem que muestra. No hay configuración/transferencia de fluidos ni acción para iniciar autocrafteo cuando la cantidad es cero. RS 2 documenta ambas funciones.

**Evidencia local:** `src/rs2.rs:1217–1233` y los botones `MB_SET`, `MB_TAKE1`, `MB_TAKE64`.<br>
**Recomendación:** permitir un recurso tipado ítem/fluido y añadir la solicitud de autocrafteo con las mismas comprobaciones de permisos que usa la Rejilla.

### P2 — Almacenamiento, filtros y Relay

- **Prioridades separadas de almacenamiento:** implementadas y cubiertas por la validación CI para inserción y extracción, con fallback/migración de `K_PRIO` y compatibilidad al copiar tarjetas antiguas. La ordenación de ítems, External Storage y discos de fluido consulta la prioridad de la operación; los tanques externos también se ordenan por ella. En fluidos todavía se procesan primero los discos y después los tanques externos, así que no hay un orden único entre ambos tipos de destino.
- **Revisión de los totales de fluidos:** `totals_matching()` llama a `ext_tanks()` con prioridad de extracción incluso para `totals()`. Ese argumento solo cambia el orden; los permisos los determina aparte `allows_tanks`, y el agregado deduplica tanques físicos antes de sumarlos. Por tanto, el orden no cambia el total ni encontré un fallo funcional ahí.
- **No hay mejora de discos/bloques de almacenamiento existentes.** Las recetas locales inspeccionadas fabrican discos nuevos a partir de carcasa + pieza de capacidad; no encontré una receta que acepte el disco existente y una pieza superior, devuelva la pieza vieja y conserve los datos, como permite RS 2.
- **Los filtros no exponen fuzzy mode.** `Filter` conserva IDs y modo de lista blanca/negra; no hay ajuste para comparar atributos/componentes de un recurso. RS 2 ofrece fuzzy mode en las configuraciones aplicables.
- **Relay con menos configuración de subred.** Horizon implementa redstone y el paso de energía, seguridad, almacenamiento y autocrafteo. No encontré controles del Relay para filtrar los recursos/patrones expuestos ni para definir acceso, fuzzy mode y prioridades de su almacenamiento de salida, que RS 2 documenta.

**Evidencia local:** `src/rscfg.rs` (prioridades/configuración), `src/almacen.rs` (mejoras de almacenamiento), `src/rsextra.rs` (Relay); recetas `data/refined_storage_horizon/recipe/disco_*.json`.

### P2 — Rejilla: faltan consulta avanzada, pins y patrones aún en inventario

- **Búsqueda simple:** nombre/ID y `@` para namespace/mod. No encontré soporte para `&&`, `||`, paréntesis, `!`, `#` tags, `$` tooltips o comparaciones de cantidades como ofrece la consulta de RS 2.
- **Sin pins manuales ni pins temporales de autocrafteo.** No encontré implementación de pins en `src/`; RS 2 mantiene recursos fijados arriba y muestra progreso mientras se fabrica.
- **No marca patrones que siguen en el inventario del jugador.** `full_listing()` añade los patrones de la red; no consulta patrones todavía no insertados que estén en el inventario. RS 2 incluye esa posibilidad en Grid y Pattern Grid.

**Evidencia local:** `src/almacen.rs:1626–1647, 3782–3797`.<br>
**Ya presente y no debe confundirse con estas brechas:** Horizon ofrece orden por cantidad/nombre/ID/última modificación, filtro de tipo y vista de recursos fabricables; su previsualización ya tiene lista/árbol, “Máx.” y notificación.

### P2/P3 — Herramientas y ergonomía

- **Llave inglesa:** la local solo rota bloques propios con `facing`; no implementa agacharse + usar para desmontar conservando la configuración, ni interoperabilidad con otras llaves etiquetadas, documentadas por RS 2. `src/rsextra.rs:922–943`.
- **Tarjeta de configuración:** Horizon copia campos de configuración, pero el código no copia las mejoras instaladas y no guarda una restricción de tipo exacto de dispositivo. RS 2 documenta copiar configuración y mejoras entre dispositivos del mismo tipo. `src/rs2.rs:1990–2038` y `src/rscfg.rs:44–45`.
- **Rejilla portátil sin consumo de energía:** el tick local la marca como alimentada y evita los costes de energía; la documentación de RS 2 indica consumo al abrir, insertar y extraer. Puede ser una decisión de diseño de Horizon, pero no es paridad literal. `src/almacen.rs:2435–2455`.
- **Deuda documental:** el README enumera como diferencia conocida solo el alcance del Monitor inalámbrico, mientras esta auditoría encuentra otras. Además, `src/rs2.rs:4` remite a `README_1.27.0.md`, archivo que no está en el árbol actual.

## Diferencias que no son “faltantes” absolutos

- **Fluidos:** Horizon ya tiene discos, bloques, rejilla e interfaz de fluidos y, en esta rama, patrones de procesamiento mixtos de ítems/fluidos. RS 2 moderno unificó recursos líquidos (y los químicos con integraciones) en la Grid/Interface principal; Horizon conserva dispositivos separados. Es una divergencia de organización/UI, no ausencia de almacenamiento de fluidos.
- **Integraciones:** JEI/REI/EMI, Mekanism (químicos y QIO), Quartz Arsenal (incluida la Wireless Crafting Grid) y Curios/Trinkets se documentan como addons o integraciones de RS 2. No las clasifico como faltantes del núcleo Horizon; conviene tratarlas como objetivos opcionales y dependientes del ecosistema Horizon.
- **La implementación ya cubre mucho del núcleo.** Están presentes, entre otros, el Relay por categorías, tarjetas normales y fallback, permisos básicos, filtro/lista blanca o negra, almacenamiento externo, interfaz de discos, red inalámbrica dentro de una dimensión, cadenas/prioridad/visibilidad del autocrafter, y filtros de vista/búsqueda del Gestor.

## Orden sugerido de trabajo restante

1. **Validación en juego:** probar el ciclo completo de un patrón mixto (entrada fluida, proceso, salida fluida/coproducto) y confirmar seguridad, bloqueo y prioridades; CI ya pasó compilación, tests y verificación `.hmod`.
2. **Paridad de autocrafteo:** añadir alternativas por tags/fuzzy y stonecutter/mesa de herrería.
3. **Conectividad:** enlazar redes entre dimensiones si Horizon lo permite.
4. **Paridad de almacenamiento:** upgrades de discos con conservación de datos, fuzzy mode de filtros y controles avanzados del Relay.
5. **Experiencia:** Monitor de fluidos/autocrafteo, DSL y pins de la Rejilla, patrones del inventario y mejoras de herramienta/tarjeta de configuración.
6. Actualizar README/comentarios después de decidir qué divergencias son intencionales y cuáles se completarán.

## Verificación y límites de esta auditoría

- `python3 .github/scripts/verify.py` y `git diff --check` **pasaron** después de los cambios de código y fixtures.
- GitHub Actions [49989214516](https://github.com/redere1234/refined-storage-horizon/actions/runs/49989214516), sobre `b4cd503`, pasó verificación inicial, compilación, `cargo test --all-targets` y `cargo horizon-mod check` del `.hmod`.
- La prueba `mixed_processing_patterns_plan_items_and_fluids` cubre codificación/lectura y planificación de patrones mixtos y fluid-only; no simula una máquina real con capacidades de fluidos. No se afirma validación en juego.
- `cargo` y `rustc` no están instalados localmente; la validación Rust de esta rama se hizo en CI.
- La comparación RS 2 fue estática: fuentes locales, recetas/recursos, changelog y documentación/código de la referencia. Las brechas de UX y el ciclo de máquina deben confirmarse en juego.

## Referencias principales

- [README local de Horizon](README.md) y [módulo de autocrafteo](src/autocraft.rs), [rejilla](src/almacen.rs), [seguridad y dispositivos RS 2](src/rs2.rs), [configuración de almacenamiento](src/rscfg.rs), [extras/Relay/llave](src/rsextra.rs).
- [Refined Storage 2 — changelog, snapshot `d33a173`](https://github.com/refinedmods/refinedstorage2/blob/d33a173/CHANGELOG.md).
- Documentación del snapshot: [Grid](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/viewing-resources/grid.adoc), [Pattern](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/autocrafting/pattern.adoc), [Pattern Grid](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/autocrafting/pattern-grid.adoc), [autocrafter](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/autocrafting/autocrafter.adoc), [Monitor de almacenamiento](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/viewing-resources/storage-monitor.adoc), [Relay](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/networking/relay.adoc), [seguridad](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/security/security-manager.adoc), [transmisor de red](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/wireless-networking/network-transmitter.adoc), [llave](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/utility/wrench.adoc) y [tarjeta de configuración](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/utility/configuration-card.adoc).
- [Documentación oficial de Refined Storage](https://refinedmods.com/refined-storage/), que mostraba la versión 3.2.1 en la consulta.
