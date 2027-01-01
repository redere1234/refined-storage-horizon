//! Refined Storage 2 for Horizon: a port of Refined Mods' storage network (MIT).
//!
//! Controllers, cables, Unidades de Disco and storage blocks, Grids (storage, crafting, pattern, fluid,
//! portable and wireless), Importers / Exporters / Interfaces / Constructors / Destructors /
//! Detectors / External Storage, Autocrafters with the Autocrafting Monitor and Manager, Relays,
//! Network Transmitter / Receiver, Security Manager and cards, Disk Interface, Storage Monitor
//! and Wireless Transmitter. The mod id stays `refined_storage_horizon` so saved worlds keep their blocks.
//!
//! Modules: `almacen` (grids, drives, disks), `autocraft` (patterns, autocrafter, monitor,
//! controller), `red` (ports, wireless terminal), `rsnet` (network discovery), `rs2` (RS 2
//! blocks), `rsextra` (storage blocks, relay, wrench), `rscfg` (side buttons), `fluidos` (fluid
//! storage), `energia` (controller energy), `visual` (block looks).

use mod_api::*;

#[macro_use]
mod lang;
mod adaptadores;
mod bateria;
mod almacen;
mod autocraft;
mod consulta;
mod energia;
mod extras;
mod fluidos;
mod logic;
mod menu;
mod nmonitor;
mod recetas;
mod red;
mod rscfg;
mod rsextra;
mod rs2;
mod rsnet;
mod rsui;
mod tank;
mod transferencia;
mod visual;
#[cfg(test)]
mod fase3_tests;
#[cfg(test)]
mod ext_tests;
#[cfg(test)]
mod bloques_tests;
#[cfg(test)]
mod payload_tests;

const MOD_ID: &str = "refined_storage_horizon";

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // 1.46.0: keys (Opciones → Controles → Refined Storage 2).
        // 2.5.0: + RS 2's «Open Wireless Network Monitor».
        for (id, default) in [("abrir_panel_inalambrico", "key.keyboard.g"), ("abrir_monitor_inalambrico", "key.keyboard.unknown"), ("abrir_monitor_red_inalambrico", "key.keyboard.unknown")] {
            let mut k = KeyRegistration::new(id, default);
            k.label = format!("key.{MOD_ID}.{id}");
            k.category = format!("key.category.{MOD_ID}");
            r.register_key_mapping(k.context(KeyConflictContext::InGame));
        }
        // 1.12.0: the storage panels (electric only), and their list payloads.
        let mut panels = almacen::block_names();
        // 1.20.0: the panel in the 16 colours of Refined Storage.
        panels.extend(rsnet::colored_names("refined_storage_horizon:panel_almacen_1").into_iter().skip(1));
        // 1.14.0: one panel (the old tiers 2 and 3 stay registered for saved worlds); no
        // battery: it draws from the cable network as it works (`energia::draw`).
        for name in panels.iter() {
            let key = r.block_key(&format!("{MOD_ID}:{name}"));
            r.block_container(&key, almacen::container());
        }
        let refs: Vec<&str> = panels.iter().map(String::as_str).collect();
        let ty = r.block_entity_type(almacen::BLOCK_ENTITY).blocks(&refs).build();
        // Only block_entity_part: it attaches the BlockPart too (never block_part as well).
        let _ = r.block_entity_part(&ty, almacen::Panel);
        // 1.13.0: the menu part keeps a menu opened with the wireless terminal open in range.
        r.menu_part(almacen::MENU, almacen::PanelMenu);
        // 1.13.0: the crafting panel (works as a tier-2 panel), its own block entity type.
        let mut names = rsnet::colored_names(almacen::CRAFT_BLOCK);
        // 1.28.0: RS 2's Pattern Grid works as the crafting panel (it encodes patterns).
        names.extend(rsnet::colored_names(rs2::PATTERN_GRID));
        for n in &names {
            let key = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_container(&key, almacen::container_craft());
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let ty = r.block_entity_type(almacen::CRAFT_ENTITY).blocks(&refs).build();
        let _ = r.block_entity_part(&ty, almacen::Panel);
        r.menu_part(almacen::MENU_CRAFT, almacen::PanelMenu);
        // 1.13.0: the importer and exporter (one block entity type), and the wireless terminal.
        // 1.16.0: + Interfaz, Constructor, Destructor and Detector (same block entity type).
        // 1.28.0: and every colour of them (RS 2).
        let mut port_all: Vec<String> = Vec::new();
        for name in red::port_names() {
            let full = format!("{MOD_ID}:{name}");
            let list = if rsnet::COLORABLE_GRAY.contains(&full.as_str()) {
                rsnet::colored_names_gray(&full)
            } else if rsnet::COLORABLE.contains(&full.as_str()) {
                rsnet::colored_names(&full)
            } else {
                vec![name.to_string()]
            };
            for n in list.iter().skip(1) {
                let key = r.block_key(&format!("{MOD_ID}:{n}"));
                r.block_container(&key, red::port_container_for(n));
            }
            port_all.extend(list);
            let key = r.block_key(&full);
            r.block_container(&key, red::port_container_for(&full));
            // Only the 1.13 ports keep their old buffer (saved worlds); none is used since 1.16.
            if name == "importador" || name == "exportador" {
                r.block_energy(&key, red::port_energy());
            }
        }
        let port_refs: Vec<&str> = port_all.iter().map(String::as_str).collect();
        let ty = r.block_entity_type(red::PORT_ENTITY).blocks(&port_refs).build();
        // Only block_entity_part: it attaches the BlockPart too (never block_part as well).
        let _ = r.block_entity_part(&ty, red::Port);
        // 2.1.3: their upgrade slots take only upgrades.
        r.menu_part(red::MENU_PORT, red::PortMenu);
        r.menu_part(red::MENU_INTERFACE, red::PortMenu);
        // 1.14.0: the autocrafter (patterns for the panel's crafting requests).
        let names = rsnet::colored_names(autocraft::BLOCK);
        for n in &names {
            let key = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_container(&key, autocraft::container());
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let ty = r.block_entity_type(autocraft::ENTITY).blocks(&refs).build();
        let _ = r.block_entity_part(&ty, autocraft::Autocrafter);
        // 1.15.0: Autocrafting Monitor and Pattern Storage. 1.15.4: each has its own screen
        // (BlockEntityPart::screen); without one Horizon opened no GUI. Only
        // block_entity_part (it attaches the BlockPart too).
        let names = rsnet::colored_names(autocraft::MONITOR);
        for n in &names {
            let key = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_container(&key, autocraft::monitor_container());
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let ty = r.block_entity_type(autocraft::MONITOR_ENTITY).blocks(&refs).build();
        let _ = r.block_entity_part(&ty, autocraft::Monitor);
        // 1.15.0: Unidad de Disco (discos de almacenamiento).
        let key = r.block_key(almacen::DRIVE_BLOCK);
        r.block_container(&key, almacen::drive_container());
        let ty = r.block_entity_type("drive_almacen").blocks(&["drive_almacen"]).build();
        let _ = r.block_entity_part(&ty, almacen::Drive);
        r.menu_part(almacen::DRIVE_MENU, almacen::DriveMenu);
        // 1.15.1: Controller.
        let mut names = rsnet::colored_names(autocraft::CONTROLLER);
        // 1.28.0: the Controlador creativo (infinite energy) is a controller too.
        names.extend(rsnet::colored_names(rs2::CREATIVE_CONTROLLER));
        for n in &names {
            let key = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_container(&key, autocraft::controller_container());
            // RS 2: the controller's own energy buffer, filled by other mods from any face.
            r.block_energy(&key, energia::controller_buffer());
        }
        for n in &names {
            let k = r.item_key(&format!("{MOD_ID}:{n}"));
            if let Ok(mut v) = autocraft::CTRL_ITEMS.lock() {
                v.push(k);
            }
            r.item_part(k, autocraft::ControllerItem);
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let ty = r.block_entity_type(autocraft::CONTROLLER_ENTITY).blocks(&refs).build();
        let _ = r.block_entity_part(&ty, autocraft::Controller);
        // 1.16.0: the storage network's own cable.
        for n in rsnet::colored_names_gray(rsnet::NET_CABLE) {
            let k = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_part(k, rsnet::NetPart);
        }
        // 2.1.3: RS 2's Wireless Transmitter owns the wireless reach: four Range Upgrade
        // slots (16 blocks + 8 per upgrade, unlimited with the creative one).
        let names = rsnet::colored_names(rsnet::TRANSMITTER);
        for n in &names {
            let k = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_container(&k, rs2::wireless_transmitter_container());
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let ty = r.block_entity_type("transmisor_red").blocks(&refs).build();
        let _ = r.block_entity_part(&ty, rs2::WirelessTransmitter);
        r.menu_part(rs2::WIRELESS_TRANSMITTER_MENU, rs2::WirelessTransmitterMenu);
        // 1.31.3: the Receptor de red has no screen (RS 2).
        for n in rsnet::colored_names(rs2::RECEIVER) {
            let k = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_part(k, rsnet::ReceiverPart);
        }
        // 1.28.0: the RS 2 blocks.
        let reg = |r: &mut dyn Registrar, base: &str, entity: &str, c: fn() -> ModContainer| -> BlockEntityTypeKey {
            let names = rsnet::colored_names(base);
            for n in &names {
                let k = r.block_key(&format!("{MOD_ID}:{n}"));
                r.block_container(&k, c());
            }
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            r.block_entity_type(entity).blocks(&refs).build()
        };
        let ty = reg(r, rs2::EMITTER, "emisor_red", rs2::emitter_container);
        let _ = r.block_entity_part(&ty, rs2::Emitter);
        let ty = reg(r, rs2::SECURITY_MANAGER, "gestor_seguridad", rs2::security_container);
        let _ = r.block_entity_part(&ty, rs2::SecurityManager);
        r.menu_part(rs2::SECURITY_MENU, rs2::SecurityMenu);
        let ty = reg(r, rs2::DISK_INTERFACE, "interfaz_discos", rs2::disk_interface_container);
        let _ = r.block_entity_part(&ty, rs2::DiskInterface);
        let ty = reg(r, rs2::AUTOCRAFTER_MANAGER, "gestor_autocrafteo", rs2::manager_container);
        let _ = r.block_entity_part(&ty, rs2::AutocrafterManager);
        // 2.5.0: RS 3.5.0's Network Monitor (16 colours) and the Wireless Network Monitor. Only
        // block_entity_part (it attaches the BlockPart too).
        let ty = reg(r, nmonitor::BLOCK, nmonitor::ENTITY, nmonitor::container);
        let _ = r.block_entity_part(&ty, nmonitor::NetworkMonitor);
        r.menu_part(nmonitor::MENU, almacen::PanelMenu);
        for m in [nmonitor::WIRELESS, nmonitor::CREATIVE_WIRELESS] {
            let k = r.item_key(m);
            r.item_part(k, nmonitor::WirelessNetworkMonitor);
        }
        for (b, e) in [(rs2::STORAGE_MONITOR, "monitor_almacen")] {
            let k = r.block_key(b);
            r.block_container(&k, rs2::monitor_container());
            let ty = r.block_entity_type(e).blocks(&[b.trim_start_matches("refined_storage_horizon:")]).build();
            let _ = r.block_entity_part(&ty, rs2::StorageMonitor);
        }
        // 1.30.0: RS 2's Portable Grid: the storage panel's container and part, on its own disc.
        for b in [rs2::PORTABLE_GRID, rs2::CREATIVE_PORTABLE_GRID] {
            let k = r.block_key(b);
            r.block_container(&k, almacen::container());
        }
        let ty = r.block_entity_type("panel_portatil").blocks(&["panel_portatil", "panel_portatil_creativo"]).build();
        let _ = r.block_entity_part(&ty, almacen::Panel);
        let k = r.item_key(rs2::NETWORK_CARD);
        r.item_part(k, rs2::NetworkCard);
        // 2.4.0: Shift + right click takes an empty disc apart (RS 2).
        for size in ["1k", "4k", "16k", "64k", "fluido_64k", "fluido_256k", "fluido_1024k", "fluido_4096k"] {
            let k = r.item_key(&format!("{MOD_ID}:disco_{size}"));
            r.item_part(k, rsextra::DiscTakeApart);
        }
        for c in [rs2::SECURITY_CARD] {
            let k = r.item_key(c);
            r.item_part(k, rs2::SecurityCard);
        }
        let k = r.item_key(rs2::CREATIVE_TERMINAL);
        r.item_part(k, red::Terminal);
        let k = r.item_key(rs2::CONFIGURATION_CARD);
        r.item_part(k, rs2::ConfigCard);
        // 1.38.5: with Shift held a pattern shows the item it makes (RS 2).
        for p in [autocraft::PATTERN_ENCODED, autocraft::PATTERN_PROCESSING] {
            let k = r.item_key(p);
            r.item_part(k, autocraft::PatternIcon);
        }
        for m in [rs2::WIRELESS_MONITOR, rs2::CREATIVE_WIRELESS_MONITOR] {
            let k = r.item_key(m);
            r.item_part(k, rs2::WirelessMonitor);
        }
        // The Autocrafting Monitor stays open from afar while in range of a transmitter.
        r.menu_part(autocraft::MONITOR_MENU, almacen::PanelMenu);
        // 1.17.0: storage blocks, external storage, relay and wrench.
        let names: Vec<&str> = rsextra::STORAGE_BLOCKS.iter().map(|b| b.trim_start_matches("refined_storage_horizon:")).collect();
        for b in rsextra::STORAGE_BLOCKS {
            let key = r.block_key(b);
            r.block_container(&key, rsextra::storage_container());
            // 1.20.0: fluid blocks take buckets and pipes through a small tank.
            if rsextra::is_fluid_block(b) {
                r.block_fluids(&key, fluidos::buffer_tanks());
            }
        }
        let ty = r.block_entity_type(rsextra::STORAGE_ENTITY).blocks(&names).build();
        let _ = r.block_entity_part(&ty, rsextra::StorageBlock);
        r.menu_part(rsextra::STORAGE_MENU, rsextra::StorageMenu);
        // 2.1.3: the block item carries its disc (no free discs from breaking and placing).
        for b in rsextra::STORAGE_BLOCKS {
            let k = r.item_key(b);
            rsextra::register_storage_item(k);
            r.item_part(k, rsextra::StorageBlockItem);
        }
        for n in rsnet::colored_names(rsextra::RELAY) {
            let relay = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_part(relay, rsextra::Relay(relay));
        }
        // 1.46.0: the relay keeps its RS 2 options in a block entity with a screen.
        let ty = reg(r, rsextra::RELAY, rsextra::RELAY_ENTITY, rsextra::relay_container);
        let _ = r.block_entity_part(&ty, rsextra::RelayEntity);
        // 1.38.5: the Almacenamiento externo is a port now (screen, filter, arms by the port tick).
        // 1.18.0: fluids.
        // 1.20.0: the Fluid Grid has its screen and a small tank (buckets, pipes).
        let names = rsnet::colored_names(fluidos::FLUID_GRID);
        for n in &names {
            let grid = r.block_key(&format!("{MOD_ID}:{n}"));
            r.block_container(&grid, fluidos::grid_container());
            r.block_fluids(&grid, fluidos::buffer_tanks());
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let ty = r.block_entity_type(fluidos::GRID_ENTITY).blocks(&refs).build();
        let _ = r.block_entity_part(&ty, fluidos::FluidGrid);
        let key = r.block_key(fluidos::FLUID_INTERFACE);
        r.block_container(&key, fluidos::interface_container());
        r.block_fluids(&key, fluidos::buffer_tanks());
        let ty = r.block_entity_type(fluidos::INTERFACE_ENTITY).blocks(&["interfaz_fluidos"]).build();
        let _ = r.block_entity_part(&ty, fluidos::FluidInterface);
        let wrench = r.item_key(rsextra::WRENCH);
        r.item_part(wrench, rsextra::Wrench);
        let terminal = r.item_key(red::TERMINAL);
        r.item_part(terminal, red::Terminal);
        // 2.1.3: RS 2's Silk Touch / Fortune recipes (an enchanted book in the pattern).
        recetas::register(r);
        almacen::register_payloads(r);
        let _ = r.register_setting(energia::setting_spec());
        let _ = r.register_setting(nmonitor::setting_spec());
        // 2.6.0: RS 2's battery on the wireless items: chargeable by any energy mod, its bar
        // under the item, spent only with the option on.
        let _ = r.register_setting(bateria::setting_spec());
        // The Portable Grid's battery (the creative one has none).
        let k = r.block_key(rs2::PORTABLE_GRID);
        r.block_energy(&k, bateria::portable_buffer());
        let k = r.item_key(rs2::PORTABLE_GRID);
        r.item_part(k, bateria::PortableItem);
        if let Ok(mut slot) = bateria::PORTABLE_ITEM.lock() {
            *slot = Some(k);
        }
        for id in bateria::ITEMS {
            let k = r.item_key(id);
            r.item_part(k, bateria::BatteryBar);
            r.item_capability(&ITEM_ENERGY, id, |_, place| Some(Box::new(bateria::ItemBattery(place.clone())) as Box<dyn EnergyHandler>));
        }
    }

    fn server_starting(&self, _host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        autocraft::reset_world();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            almacen::server_tick(host);
        }
    }

    /// 2.1.3: a storage block's item takes its disc with it.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        rsextra::storage_block_drops(level, event);
        autocraft::controller_drops(level, event);
        bateria::portable_drops(level, event);
        Flow::Continue
    }

    /// 1.46.0: RS 2's «Construir» permission when placing a network block.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        if rs2::build_allowed(host, event) { Flow::Continue } else { Flow::Cancel }
    }

    /// 2.6.5: RS 3.5's Storage Monitor: a left click on its front extracts what it shows.
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        if rs2::monitor_left_click(host, event.pos, event.face) { Flow::Cancel } else { Flow::Continue }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        lang::sync(&*host);
        // 1.46.0: RS 2's keys to open the wireless grid / crafting monitor from the inventory.
        if host.consume_click(MOD_ID, "abrir_panel_inalambrico") && host.mod_screen().is_none() {
            almacen::send_key_open(host, 0);
        }
        if host.consume_click(MOD_ID, "abrir_monitor_inalambrico") && host.mod_screen().is_none() {
            almacen::send_key_open(host, 1);
        }
        if host.consume_click(MOD_ID, "abrir_monitor_red_inalambrico") && host.mod_screen().is_none() {
            almacen::send_key_open(host, 2);
        }
        almacen::client_tick(host);
        autocraft::flush_name(host);
        rsui::client_tick(host);
    }

    fn screen_char_typed_pre(&self, _host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        // 2.6.5: RS 3.5's Priority / Security Card screens over ours, and the Detector's field.
        if rsui::open() {
            return if rsui::char_typed(event.c) { Flow::Cancel } else { Flow::Continue };
        }
        if event.screen.menu == Some(red::MENU_PORT) && rsui::det_char(event.c) {
            return Flow::Cancel;
        }
        if event.screen.menu == Some(autocraft::MENU) && autocraft::edit_char(event.c) {
            return Flow::Cancel;
        }
        if event.screen.menu == Some(rs2::MANAGER_MENU) && rs2::manager_char(event.c) {
            return Flow::Cancel;
        }
        if event.screen.menu == Some(nmonitor::MENU) && nmonitor::on_char(event.c) {
            return Flow::Cancel;
        }
        if almacen::our_screen(event.screen) && almacen::on_char(event.c) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_key_pressed_pre(&self, _host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if rsui::open() {
            return if rsui::key(event.key) { Flow::Cancel } else { Flow::Continue };
        }
        if event.screen.menu == Some(red::MENU_PORT) && rsui::det_key(event.key) {
            return Flow::Cancel;
        }
        if event.screen.menu == Some(autocraft::MENU) && autocraft::edit_key(event.key) {
            return Flow::Cancel;
        }
        if event.screen.menu == Some(rs2::MANAGER_MENU) && rs2::manager_key(event.key) {
            return Flow::Cancel;
        }
        if event.screen.menu == Some(nmonitor::MENU) && nmonitor::on_key(event.key) {
            return Flow::Cancel;
        }
        if almacen::our_screen(event.screen) && almacen::on_key(event.key) { Flow::Cancel } else { Flow::Continue }
    }

    // 1.43.0: RS 2's autocrafting preview over the panel: drawn last, takes every press.
    fn screen_render_post(&self, _host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if event.screen.menu == Some(nmonitor::MENU) {
            nmonitor::set_mouse(event.screen);
        }
        if almacen::our_screen(event.screen) && almacen::dialog_open() {
            almacen::draw_dialog(&mut *event.draw, event.screen);
        }
        rsui::render(_host, &mut *event.draw, event.screen);
    }

    fn screen_mouse_button_pressed_pre(&self, _host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if rsui::press(event.screen, event.button) {
            return Flow::Cancel;
        }
        // 2.6.5: RS 3.5: a right click on a card in the Security Manager opens its screen.
        if event.screen.menu == Some(rs2::SECURITY_MENU) && event.button == 1 && rs2::security_card_click(event.screen) {
            return Flow::Cancel;
        }
        if almacen::our_screen(event.screen) && almacen::dialog_press(event.screen, event.button) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(&self, _host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if rsui::open() {
            return if rsui::scroll(event.scroll[1]) { Flow::Cancel } else { Flow::Continue };
        }
        if event.screen.menu == Some(red::MENU_PORT) && rsui::det_scroll(event.scroll[1]) {
            return Flow::Cancel;
        }
        if event.screen.menu == Some(rs2::MANAGER_MENU) {
            return if rs2::manager_scroll(_host, event.scroll[1]) { Flow::Cancel } else { Flow::Continue };
        }
        if event.screen.menu == Some(nmonitor::MENU) {
            return if nmonitor::scroll(_host, event.screen, event.scroll[1]) { Flow::Cancel } else { Flow::Continue };
        }
        if event.screen.menu == Some(autocraft::CONTROLLER_MENU) {
            let n = autocraft::controller_count();
            return if autocraft::controller_scroll(event.screen, event.scroll[1], n) { Flow::Cancel } else { Flow::Continue };
        }
        if almacen::our_screen(event.screen) && almacen::on_scroll(event.screen, event.scroll[1]) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        rsui::closed();
        if almacen::our_screen(event.screen) || red::our_screen(event.screen) || autocraft::our_screen(event.screen) {
            almacen::on_close();
            autocraft::stop_editing();
        }
        if event.screen.menu == Some(rs2::MANAGER_MENU) {
            almacen::on_close();
            rs2::manager_closed();
        }
        if event.screen.menu == Some(nmonitor::MENU) {
            almacen::on_close();
            nmonitor::closed();
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        lang::sync(host);
        let id = event.stack.item().id(host);
        // 2.6.0: the wireless items' stored energy first (RS 2's line).
        let mut lines = bateria::tooltip(event.stack, &id);
        lines.extend(almacen::tooltip(&id));
        lines.extend(autocraft::tooltip(host, event.stack, &id));
        lines.extend(red::tooltip(event.stack, &id));
        lines.extend(rs2::tooltip(event.stack, &id));
        lines.extend(nmonitor::tooltip(event.stack, &id));
        // 1.19.1: two short lines under the item's name; Shift shows the rest.
        let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
        for line in almacen::compact_lines(lines, shift, false) {
            event.lines.push((Text::literal(line), u32::MAX));
        }
    }
}

/// The saved key of a port's general filter (item ids joined by `|`).
const FILTER_KEY: &str = "filtro_gen";

/// SDK ee172b7: screen slots are bare positions again (c666da0 had wrapped them in `ScreenSlot`).
pub(crate) fn slots_of(v: Vec<Option<[f32; 2]>>) -> Vec<Option<[f32; 2]>> {
    v
}

/// SDK c666da0: the placer's view angles moved into `PlacementSource::Player`.
pub(crate) fn placer_yaw_pitch(ctx: &PlacementContext) -> (f32, f32) {
    match ctx.source {
        PlacementSource::Player { yaw, pitch, .. } => (yaw, pitch),
        _ => (0.0, 0.0),
    }
}
