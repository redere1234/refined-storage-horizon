<p align="center">
  <img src="icon.png" alt="Refined Storage Horizon" width="160">
</p>

<h1 align="center">Refined Storage Horizon</h1>

<p align="center">
  <b>Toda tu base en una sola red. · Your whole base in one network.</b><br>
  <sub>Port de / Port of <a href="https://github.com/refinedmods/refinedstorage2">Refined Storage 2</a> para <a href="https://playhorizon.dev">Horizon</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/versi%C3%B3n-2.1.0-3b82f6?style=for-the-badge" alt="version 2.1.0">
  <img src="https://img.shields.io/badge/Horizon-Nightly%202026--12--13-8b5cf6?style=for-the-badge" alt="Horizon Nightly 2026-12-13">
  <img src="https://img.shields.io/badge/Minecraft-26.3-22c55e?style=for-the-badge" alt="Minecraft 26.3">
  <img src="https://img.shields.io/badge/licencia-MIT-f59e0b?style=for-the-badge" alt="MIT">
</p>

<p align="center">
  <a href="#-español">🇪🇸 Español</a> · <a href="#-english">🇺🇸 English</a>
</p>

---

## 🇪🇸 Español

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
| ⬆️ | **Mejoras y logros** | Velocidad, stack, fortuna, toque de seda y regulador. |

### 📥 Instalar

1. Usa **Horizon Nightly 2026-12-13** (build `7ec3f5b`).
2. Descarga `refined_storage_horizon-2.1.0.hmod` desde [Releases](https://github.com/redere1234/refined-storage-horizon/releases).
3. Ponlo en tu carpeta de mods de Horizon y abre el juego.

### 🛠️ Compilar

```sh
cargo horizon-mod build --wasm
```

SDK fijado en `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`, API 0.2, Rust 1.99.1.

### 📜 Cambios

**2.1.0**
- Nuevo nombre: **Refined Storage Horizon**, id `refined_storage_horizon` (antes `ayudantes_isla`). Los mundos con la versión anterior pierden los bloques del mod.
- Para Horizon Nightly 2026-12-13 (`7ec3f5b`).

**2.0.0**
- Solo Refined Storage 2: fuera los ayudantes de isla.
- El Controlador guarda 32 000 FE; la autofabricación prueba todos los patrones de un mismo ítem.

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
| ⬆️ | **Upgrades and advancements** | Speed, stack, fortune, silk touch and regulator. |

### 📥 Install

1. Run **Horizon Nightly 2026-12-13** (build `7ec3f5b`).
2. Download `refined_storage_horizon-2.1.0.hmod` from [Releases](https://github.com/redere1234/refined-storage-horizon/releases).
3. Drop it in your Horizon mods folder and launch the game.

### 🛠️ Build

```sh
cargo horizon-mod build --wasm
```

SDK pinned to `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`, API 0.2, Rust 1.99.1.

### 📜 Changelog

**2.1.0**
- New name: **Refined Storage Horizon**, id `refined_storage_horizon` (was `ayudantes_isla`). Worlds from the previous version lose the mod's blocks.
- Built for Horizon Nightly 2026-12-13 (`7ec3f5b`).

**2.0.0**
- Refined Storage 2 only: the island helpers are gone.
- The Controller holds 32,000 FE; autocrafting tries every pattern for the same item.

---

<p align="center">
  Hecho por / Made by <b>Dinorap</b> · <a href="https://github.com/redere1234">@redere1234</a><br>
  <sub>Basado en / Based on Refined Storage 2 © Refined Mods (MIT). No afiliado a Refined Mods / Not affiliated with Refined Mods. Ver / See <a href="LICENSE_REFINED_STORAGE.md">LICENSE_REFINED_STORAGE.md</a>.</sub>
</p>
