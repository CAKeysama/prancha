//! O plugin de registro do Tauri. O resto do diagnóstico (filtro de dados pessoais, relatório, marca de
//! sessão) fica no núcleo, em `prancha_core::diagnostics`, que reexporta aqui.

use std::path::Path;

pub use prancha_core::diagnostics::*;

/// O plugin de registro: arquivo `logs/prancha.log` na pasta de dados, 2 MB por arquivo, 5 arquivos.
pub fn plugin<R: tauri::Runtime>(data_dir: &Path, verbose: bool) -> tauri::plugin::TauriPlugin<R> {
    use tauri_plugin_log::{Builder, RotationStrategy, Target, TargetKind, TimezoneStrategy};
    let mut builder = Builder::new()
        .clear_targets()
        .target(Target::new(TargetKind::Folder { path: log_dir(data_dir), file_name: Some(LOG_FILE.into()) }))
        .max_file_size(MAX_LOG_FILE_BYTES)
        .rotation_strategy(RotationStrategy::KeepSome(KEEP_OLD_LOG_FILES))
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .level(log::LevelFilter::Info)
        .format(|out, message, record| out.finish(format_args!("{}", format_line(record.level(), record.target(), &message.to_string()))));
    if cfg!(debug_assertions) {
        builder = builder.target(Target::new(TargetKind::Stdout));
    }
    for noisy in NOISY_TARGETS {
        builder = builder.level_for(*noisy, log::LevelFilter::Warn);
    }
    if verbose {
        for own in OWN_TARGETS {
            builder = builder.level_for(*own, log::LevelFilter::Debug);
        }
    }
    builder.build()
}
