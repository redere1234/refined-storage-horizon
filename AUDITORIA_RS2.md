# Auditoría comparativa: Refined Storage Horizon y Refined Storage 2

**Fecha:** 17 de diciembre de 2026<br>
**Rama de trabajo:** `arena/a6190e70-refined-storage-horizon`<br>
**Commit de implementación compilado:** `3a86b03`<br>
**Horizon (base comparada):** 2.1.7, commit `e0aebbda`<br>
**Referencia:** `refinedmods/refinedstorage2`, `develop` en `d33a173017a1b518afa67524ba920d5833bdbabf` (14 de octubre de 2026). El sitio oficial consultado muestra Refined Storage 3.2.1, publicada el 7 de junio de 2026.

> Los números 2.1.7 y 3.2.1 pertenecen a proyectos y ciclos distintos: no son versiones equivalentes ni sirven por sí solos para medir cuánto “atrás” está Horizon. Esta auditoría compara funciones y comportamiento documentados, no números de versión.

## Resumen ejecutivo

Horizon ya incluye una implementación amplia del núcleo: redes y cables de colores, discos y almacenamiento de ítems y fluidos, rejillas, puertos, autocrafteo, Relay, seguridad, dispositivos inalámbricos, mejoras y varias interfaces de gestión. También están implementados varios detalles recientes de RS 2, como prioridades de autocrafters, cadenas, filtros de vista/búsqueda del Gestor y la previsualización de autocrafteo con vista de árbol, cantidad máxima y notificación.

Las brechas más importantes no son “faltan todos estos bloques”, sino **diferencias de semántica o funciones concretas**. En esta rama ya se implementaron cambios para las brechas iniciales de seguridad, prioridades de almacenamiento y coproductos de autocrafteo; aún falta validarlos con Rust/juego. Después, las brechas pendientes de mayor alcance son recetas fluidas y conectividad inalámbrica entre dimensiones. Mejoras de almacenamiento y de la Rejilla ampliarían la paridad, pero son menos urgentes.

### Estado de trabajo en esta rama

- **Implementado en la rama:** seguridad fail-closed y combinación de gestores; prioridades separadas con compatibilidad de guardados/tarjetas antiguas; coproductos en patrones de procesamiento y planificador; modo de bloqueo «esperar todos los resultados». GitHub Actions ya compiló el mod y validó el `.hmod`; quedan pruebas Rust/runtime.
- **Aún pendiente:** patrones de fluidos/recetas mixtas, alternativas por tags/fuzzy en patrones, stonecutter y mesa de herrería, enlace de redes entre dimensiones, Monitor de fluidos/autocrafteo, upgrades de discos, fuzzy mode de filtros y las brechas de Grid/herramientas restantes.
- Las integraciones opcionales (JEI/REI/EMI, Mekanism, Quartz Arsenal, Curios/Trinkets) siguen **fuera del núcleo requerido**.

## Hallazgos priorizados

### P0 — Seguridad: corregida en la rama; compilación CI aprobada, faltan pruebas/runtime

1. Una red con Gestor(es) de seguridad y sin tarjeta aplicable ahora **deniega**; redes sin gestores siguen abiertas.
2. `decide_managers()` evalúa primero las reglas personales de todos los gestores: cualquier denegación prevalece y una concesión basta solo si no hay denegación. Si ningún gestor tiene regla personal aplicable, se evalúan los fallbacks con la misma precedencia. El orden de recorrido ya no decide el resultado.
3. `permitted()` consulta `ServerHost::operator_level(uuid)` y da bypass a niveles mayores que cero, según la API de Horizon.

**Estado:** implementado en `src/rs2.rs`; se actualizaron las aserciones de `src/fase3_tests.rs` para falta de tarjetas, varios gestores/fallbacks y niveles de operador. GitHub Actions compiló el mod y pasó `cargo horizon-mod check` en el commit `3a86b03`; las pruebas unitarias Rust no forman parte de ese workflow y siguen sin ejecutarse localmente porque no hay `cargo`/`rustc`.<br>
**Pendiente:** ejecutar esas pruebas y confirmar en juego la política de denegación prioritaria y el bypass de operadores.

### P1 — Autocrafteo: el modelo actual sigue siendo esencialmente de ítems

- **No hay patrones de fluidos ni recetas mixtas.** `Pattern` y el planificador siguen operando con `ItemStack`; Horizon almacena fluidos, pero no los fabrica.
- **Coproductos de patrones de procesamiento:** implementados en el árbol de trabajo. El codificador conserva las nueve salidas, el disco de patrones las persiste, la Rejilla las marca como fabricables y el planificador consume coproductos al construir recetas. El autocrafter espera a que vuelva el conjunto declarado. Falta ejecutar pruebas Rust y probar máquinas reales.
- **No se encontraron alternativas de ingredientes por tag.** El patrón local guarda un ítem concreto por entrada; RS 2 permite alternativas, incluidos tags de Minecraft, y fuzzy mode en patrones.
- **Bloqueo «hasta recibir todos los resultados»:** implementado en el árbol de trabajo. La cabeza de la cadena bloquea nuevas inserciones de procesamiento hasta recibir cada salida declarada; la prueba unitaria está añadida, pero no ejecutada.
- **La Rejilla de patrones no codifica piedra/cortador ni mesa de herrería.** La codificación local resuelve recetas de crafteo y patrones de procesamiento; RS 2 documenta ambos tipos adicionales.

**Evidencia local:** `src/autocraft.rs` (serialización de patrones, coproductos, planificación y bloqueo); `src/almacen.rs` (salidas de la Rejilla de patrones).<br>
**Pendiente:** modelar fluidos y alternativas de ingredientes, añadir tipos de receta y validar en Rust/juego los cambios implementados.

### P1 — Emisor/Receptor: no enlazan redes entre dimensiones

El Emisor descarta la tarjeta cuando apunta a otra dimensión (`other_dim`) y muestra ese estado como error. La documentación de RS 2 dice que el transmisor puede operar tanto en la dimensión actual como entre dimensiones. El comentario local que afirma que RS 2 solo enlaza dentro de una dimensión contradice la referencia consultada.

**Evidencia local:** `src/rs2.rs:159–166`.<br>
**Recomendación:** confirmar las capacidades del SDK de Horizon para localizar/consultar receptores en otra dimensión; si están disponibles, implementar y probar reconexión y chunks descargados. Si no, documentarlo como limitación de plataforma.

### P1 — Monitor de almacenamiento: solo cubre el caso básico de ítems

El monitor local configura un `ItemStack`, enseña la cantidad de ítems y permite sacar 1 o 64; también inserta el ítem que muestra. No hay configuración/transferencia de fluidos ni acción para iniciar autocrafteo cuando la cantidad es cero. RS 2 documenta ambas funciones.

**Evidencia local:** `src/rs2.rs:1217–1233` y los botones `MB_SET`, `MB_TAKE1`, `MB_TAKE64`.<br>
**Recomendación:** permitir un recurso tipado ítem/fluido y añadir la solicitud de autocrafteo con las mismas comprobaciones de permisos que usa la Rejilla.

### P2 — Almacenamiento, filtros y Relay

- **Prioridades separadas de almacenamiento:** implementadas en el árbol de trabajo para inserción y extracción, con fallback/migración de `K_PRIO` y compatibilidad al copiar tarjetas antiguas. La ordenación de ítems, External Storage y discos de fluido consulta la prioridad de la operación; los tanques externos también se ordenan por ella. En fluidos todavía se procesan primero los discos y después los tanques externos, así que no hay un orden único entre ambos tipos de destino.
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

- **Fluidos:** Horizon ya tiene discos, bloques, rejilla e interfaz de fluidos. RS 2 moderno unificó recursos líquidos (y los químicos con integraciones) en la Grid/Interface principal; Horizon conserva dispositivos separados. Eso es una divergencia de organización/UI, no ausencia de almacenamiento de fluidos.
- **Integraciones:** JEI/REI/EMI, Mekanism (químicos y QIO), Quartz Arsenal (incluida la Wireless Crafting Grid) y Curios/Trinkets se documentan como addons o integraciones de RS 2. No las clasifico como faltantes del núcleo Horizon; conviene tratarlas como objetivos opcionales y dependientes del ecosistema Horizon.
- **La implementación ya cubre mucho del núcleo.** Están presentes, entre otros, el Relay por categorías, tarjetas normales y fallback, permisos básicos, filtro/lista blanca o negra, almacenamiento externo, interfaz de discos, red inalámbrica dentro de una dimensión, cadenas/prioridad/visibilidad del autocrafter, y filtros de vista/búsqueda del Gestor.

## Orden sugerido de trabajo restante

1. **Validar lo implementado en esta rama:** ejecutar pruebas/compilación Rust y revisar seguridad, coproductos, bloqueo y prioridades en juego; resolver fallos antes de ampliar alcance.
2. **Autocrafteo:** diseñar el modelo tipado de fluidos + ítems y después añadir alternativas por tags/fuzzy y stonecutter/mesa de herrería.
3. **Conectividad:** enlazar redes entre dimensiones si Horizon lo permite.
4. **Paridad de almacenamiento:** upgrades de discos con conservación de datos, fuzzy mode de filtros y controles avanzados del Relay.
5. **Experiencia:** Monitor de fluidos/autocrafteo, DSL y pins de la Rejilla, patrones del inventario y mejoras de herramienta/tarjeta de configuración.
6. Actualizar README/comentarios después de decidir qué divergencias son intencionales y cuáles se completarán.

## Verificación y límites de esta auditoría

- `git diff --check` **pasó**. `python3 .github/scripts/verify.py` **pasó**: versión, metadatos, JSON y changelog coherentes. También se parsearon 27 JSON bajo los directorios de menús e idiomas (incluidos los 12 archivos tocados).
- Tree-sitter encontró cero errores sintácticos en siete archivos Rust modificados; esto no comprueba tipos ni sustituye una compilación.
- GitHub Actions [compiló y verificó el `.hmod`](https://github.com/redere1234/refined-storage-horizon/actions/runs/49981452234) en `3a86b03`: los trabajos de verificación, compilación y `cargo horizon-mod check` terminaron con éxito.
- Hay **71 tests Rust** anotados en `src/`, pero no se ejecutaron: el workflow no los invoca y `cargo`/`rustc` no están instalados localmente. No se afirma que los tests unitarios hayan pasado.
- La comparación fue estática: fuentes locales, recetas/recursos, changelog y documentación/código de la referencia. Las brechas de UX deben confirmarse en juego antes de priorizar su implementación.

## Referencias principales

- [README local de Horizon](README.md) y [módulo de autocrafteo](src/autocraft.rs), [rejilla](src/almacen.rs), [seguridad y dispositivos RS 2](src/rs2.rs), [configuración de almacenamiento](src/rscfg.rs), [extras/Relay/llave](src/rsextra.rs).
- [Refined Storage 2 — changelog, snapshot `d33a173`](https://github.com/refinedmods/refinedstorage2/blob/d33a173/CHANGELOG.md).
- Documentación del snapshot: [Grid](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/viewing-resources/grid.adoc), [Pattern](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/autocrafting/pattern.adoc), [Pattern Grid](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/autocrafting/pattern-grid.adoc), [autocrafter](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/autocrafting/autocrafter.adoc), [Monitor de almacenamiento](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/viewing-resources/storage-monitor.adoc), [Relay](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/networking/relay.adoc), [seguridad](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/security/security-manager.adoc), [transmisor de red](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/wireless-networking/network-transmitter.adoc), [llave](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/utility/wrench.adoc) y [tarjeta de configuración](https://github.com/refinedmods/refinedstorage2/blob/d33a173/docs/pages/utility/configuration-card.adoc).
- [Documentación oficial de Refined Storage](https://refinedmods.com/refined-storage/), que mostraba la versión 3.2.1 en la consulta.
