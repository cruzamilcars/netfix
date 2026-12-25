mod admin;
mod arpwatch;
mod battery;
mod bufferbloat;
mod diag;
mod history;
mod hosts;
mod i18n;
mod monitor;
mod net_ops;
mod posture;
mod qos;
mod router_admin;
mod savedwifi;
mod shield;
mod spooler;
mod speedtest;
mod startup;
mod storage;
mod uptime;
mod wifi;
mod wol;

use admin::{check_updates, download_latest_release, get_app_version, is_admin, relaunch_as_admin};
// generate_handler referencia estos símbolos a través del macro __cmd__*
#[allow(unused_imports)]
use diag::{dns_lookup, get_network_info, ping_host, ping_monitor, trace_route};
use history::{browser_history, delete_browser_history, get_browsers, get_dns_cache};
use i18n::set_lang;
use monitor::{kill_app, start_monitor, stop_monitor, MonitorState};
use net_ops::{clear_dns_cache, get_os_info, net_action, save_export};
use wifi::{get_wifi_info, get_wifi_password, wifi_scan};
use qos::{apply_priority, clear_priority};
use shield::{scan_devices, dns_profiles, apply_dns_profile, current_dns_servers, router_status, upnp_list_port_mappings, upnp_delete_port_mapping};
use storage::disk_health;
use battery::battery_health;
use posture::{posture_fix, security_posture};
use startup::{startup_disable, startup_items};
use uptime::system_uptime;
use hosts::hosts_audit;
use arpwatch::arp_watch;
use wol::wol_send;
use spooler::spooler_status;
use savedwifi::saved_wifi_networks;
use speedtest::speed_test;
use bufferbloat::bufferbloat_test;
use router_admin::{detect_fritz, fritz_get_wifi, fritz_set_ssid, fritz_set_channel, fritz_set_password, open_router_panel};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .manage(MonitorState::default())
        .invoke_handler(tauri::generate_handler![
            net_action,
            get_os_info,
            clear_dns_cache,
            save_export,
            is_admin,
            relaunch_as_admin,
            check_updates,
            get_app_version,
            get_wifi_info,
            get_wifi_password,
            wifi_scan,
            get_network_info,
            disk_health,
            battery_health,
            startup_items,
            startup_disable,
            current_dns_servers,
            security_posture,
            posture_fix,
            system_uptime,
            hosts_audit,
            arp_watch,
            wol_send,
            spooler_status,
            saved_wifi_networks,
            speed_test,
            bufferbloat_test,
            download_latest_release,
            ping_host,
            ping_monitor,
            trace_route,
            dns_lookup,
            start_monitor,
            stop_monitor,
            kill_app,
            get_dns_cache,
            get_browsers,
            browser_history,
            delete_browser_history,
            apply_priority,
            clear_priority,
            set_lang,
            scan_devices,
            dns_profiles,
            apply_dns_profile,
            router_status,
            upnp_list_port_mappings,
            upnp_delete_port_mapping,
            detect_fritz,
            fritz_get_wifi,
            fritz_set_ssid,
            fritz_set_channel,
            fritz_set_password,
            open_router_panel
        ]);

    // Una sola instancia: si ya está abierta, enfoca su ventana.
    #[cfg(desktop)]
    {
        use tauri::Manager;
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }));
    }

    builder
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}