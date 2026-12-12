# Refined Storage Horizon

Port de **Refined Storage 2** (Refined Mods, licencia MIT) para [Horizon](https://playhorizon.dev) (Minecraft 26.3).

Autores: **Dinorap** ([redere1234](https://github.com/redere1234)).

## Qué trae

Controlador con su propia energía (cualquier mod de energía lo carga; se puede desactivar en Opciones > Mods), Cable en 16 colores, Unidad de Disco, bloques de almacenamiento de ítems y fluidos, Rejillas (almacenamiento, fabricación, patrones y fluidos), Rejilla portátil, Panel y Transmisor inalámbricos, Importador, Exportador, Interfaz, Constructor, Destructor, Detector, Almacenamiento externo, Autofabricador con Gestor y Monitor, Relay, Emisor y Receptor de red, Gestor de seguridad, Interfaz de discos, Monitor de almacenamiento, mejoras y logros.

## Compilar

```
cargo horizon-mod build --wasm
```

Hecho para Horizon `11cd4438f756aa5ed1fb90802dfde0cf7a9e38be` (Nightly 2026-12-06), API 0.2.

## Cambios

### 2.1.0
- Nuevo nombre: Refined Storage Horizon. Id del mod `refined_storage_horizon` (antes `ayudantes_isla`): los mundos con la versión anterior pierden los bloques del mod.
- Actualizado al SDK 11cd443.

### 2.0.0
- Solo Refined Storage 2: quitados los ayudantes de isla y lo que no es de RS 2.
- El Controlador guarda 32 000 FE; la autofabricación prueba todos los patrones de un mismo ítem.

## Licencia

MIT. Basado en Refined Storage 2 de Refined Mods (ver `LICENSE_REFINED_STORAGE.md`).
