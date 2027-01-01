//! O Prancha no Android: os mesmos comandos do desktop (crates/prancha-app), com a configuração deste app.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    prancha_app::run(tauri::generate_context!())
}

/// O `FollowWorker` (WorkManager) verifica as obras acompanhadas com o app fechado. Devolve em JSON os avisos e se
/// parte ficou para outra tentativa.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_prancha_PranchaNative_checkFollowing<'caller>(
    mut env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    data_dir: jni::objects::JString<'caller>,
    context: jni::objects::JObject<'caller>,
    extensions: jni::objects::JObject<'caller>,
    last_attempt: jni::sys::jboolean,
) -> jni::objects::JString<'caller> {
    env.with_env(|env| -> Result<_, jni::errors::Error> {
        let dir = data_dir.try_to_string(env)?;
        let json = prancha_app::android::check_following(env, context, extensions, dir.into(), last_attempt).unwrap_or_else(|e| {
            log::warn!("verificação em segundo plano: {e}");
            r#"{"notices":[],"again":true}"#.into()
        });
        jni::objects::JString::from_str(env, json)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// O Android mandou o `FollowWorker` parar.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_prancha_PranchaNative_stopFollowing<'caller>(_env: jni::EnvUnowned<'caller>, _class: jni::objects::JClass<'caller>) {
    prancha_app::android::stop_following();
}

/// Os widgets (`Widgets.kt`): grava o que eles mostram. Devolve se vale chamar `fetchWidgetCovers` em seguida.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_prancha_PranchaNative_refreshWidgets<'caller>(
    env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    data_dir: jni::objects::JString<'caller>,
) -> jni::sys::jboolean {
    for_widgets(env, data_dir, prancha_app::android::refresh_widgets)
}

/// Busca o que falta nos widgets, com o app aberto. Devolve se algo mudou.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_prancha_PranchaNative_fetchWidgetCovers<'caller>(
    env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    data_dir: jni::objects::JString<'caller>,
) -> jni::sys::jboolean {
    for_widgets(env, data_dir, prancha_app::android::fetch_widget_covers)
}

/// O botão de adicionar do widget Recomendado. Devolve se a obra passou a ser acompanhada.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_prancha_PranchaNative_followFromWidget<'caller>(
    env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    data_dir: jni::objects::JString<'caller>,
    id: jni::sys::jlong,
) -> jni::sys::jboolean {
    for_widgets(env, data_dir, |dir| prancha_app::android::follow_from_widget(dir, id))
}

#[cfg(target_os = "android")]
fn for_widgets(mut env: jni::EnvUnowned, data_dir: jni::objects::JString, action: impl FnOnce(&std::path::Path) -> Result<bool, String>) -> jni::sys::jboolean {
    env.with_env(|env| -> Result<_, jni::errors::Error> {
        let dir = data_dir.try_to_string(env)?;
        Ok(action(dir.as_ref()).unwrap_or_else(|e| {
            log::warn!("widgets: {e}");
            false
        }) as jni::sys::jboolean)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// O Kotlin vai encerrar o processo de propósito (a troca do ícone com o app aberto): fecha a sessão como num fechamento normal.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_prancha_PranchaNative_closeSession<'caller>(_env: jni::EnvUnowned<'caller>, _class: jni::objects::JClass<'caller>) {
    prancha_app::android::close_session();
}
