# Refined Storage Horizon

Port de **Refined Storage 2** (Refined Mods, licencia MIT) para [Horizon](https://playhorizon.dev) (Minecraft 26.3).

Autores: **Dinorap** ([redere1234](https://github.com/redere1234)).

## Qué trae

Controlador con su propia energía (cualquier mod de energía lo carga; se puede desactivar en Opciones > Mods), Cable en 16 colores, Unidad de Disco, bloques de almacenamiento de ítems y fluidos, Rejillas (almacenamiento, fabricación, patrones y fluidos), Rejilla portátil, Panel y Transmisor inalámbricos, Importador, Exportador, Interfaz, Constructor, Destructor, Detector, Almacenamiento externo, Autofabricador con Gestor y Monitor, Relay, Emisor y Receptor de red, Gestor de seguridad, Interfaz de discos, Monitor de almacenamiento, mejoras y logros.

## Compilar

```
cargo horizon-mod build --wasm
```

Hecho para Horizon `f1bb66f353cf67f2aa4665293fc75c8d91186fc7` (Nightly 2026-11-22), API 0.2.

## Cambios

### 2.1.0
- Nuevo nombre: Refined Storage Horizon. Id del mod `refined_storage_horizon` (antes `ayudantes_isla`): los mundos con la versión anterior pierden los bloques del mod.
- Para Horizon Nightly 2026-11-22 (f1bb66f).

### 2.0.0
- Solo Refined Storage 2: quitados los ayudantes de isla y lo que no es de RS 2.
- El Controlador guarda 32 000 FE; la autofabricación prueba todos los patrones de un mismo ítem.

## Licencia

MIT. Basado en Refined Storage 2 de Refined Mods (ver `LICENSE_REFINED_STORAGE.md`).
