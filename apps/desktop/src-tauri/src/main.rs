// Impede a janela de console extra no Windows em builds de release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Com o driver da NVIDIA, o WebKitGTK costuma abrir a janela em branco ou fechar ao redimensionar quando desenha por
/// DMA-BUF. Só nesses computadores, e sem passar por cima da escolha de quem já definiu a variável.
/// Ver https://v2.tauri.app/develop/debug/linux-graphics/.
#[cfg(target_os = "linux")]
fn avoid_blank_window_on_nvidia() {
    const SWITCH: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::path::Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os(SWITCH).is_none() {
        // SAFETY: é a primeira coisa do programa, antes de existir outra thread.
        unsafe { std::env::set_var(SWITCH, "1") };
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    avoid_blank_window_on_nvidia();
    prancha_lib::run()
}
