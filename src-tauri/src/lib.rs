mod voice_catalog;
mod extensions;
mod plugins;
mod pty;
mod audio;
mod audio_device;
mod note_stream;
mod wav_output;
mod note_voice;
mod effects;
mod commands;
mod credentials;
mod diagnostics;
mod elevenlabs;
mod providers_cloud;
mod evbank;
mod export;
mod midi;
mod project_io;
mod settings;
mod shell;
mod voice_provider;
mod voicebank_commands;
mod worker;
mod vocal;
mod singing;

use commands::WorkerState;
use shell::ShellState;
use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(WorkerState::default())
        .manage(singing::SingingState::default())
        .manage(elevenlabs::ElevenLabsState::default())
        .manage(export::ExportState::default())
        .manage(ShellState::default())
        .manage(pty::PtyState::default())
        .manage(voice_catalog::DownloadState::default())
        .invoke_handler(tauri::generate_handler![
            commands::list_voices,
            singing::singing_status,
            singing::singing_configure,
            singing::singing_install,
            singing::singing_render,
            singing::singing_cancel,
            singing::singing_list_models,
            singing::singing_update,
            singing::singing_uninstall,
            singing::singing_diagnose,
            singing::singing_clear_cache,
            singing::singing_check_lyrics,
            singing::singing_onnx_providers,
            commands::get_voices_dir,
            commands::get_storage_stats,
            commands::clear_app_caches,
            commands::check_for_updates,
            commands::exit_app,
            voicebank_commands::evbank_list,
            voicebank_commands::evbank_install,
            voicebank_commands::evbank_verify,
            voicebank_commands::evbank_uninstall,
            voicebank_commands::evbank_export,
            voicebank_commands::evbank_pack,
            voicebank_commands::evbank_dir,
            voicebank_commands::evbank_preview,
            commands::synthesize,
            commands::read_audio,
            commands::read_mix_preview,
            commands::preview_note,
            commands::export_audio,
            commands::get_settings,
            commands::save_settings,
            commands::import_audio,
            commands::audio_waveform,
            commands::render_mix,
            commands::fx_eq_response,
            commands::get_app_info,
            audio_device::list_audio_devices,
            audio_device::list_audio_environment,
            audio_device::test_audio_output,
            midi::import_midi_file,
            midi::export_midi_file,
            voice_provider::list_voice_providers,
            voice_provider::get_voice_engines_status,
            credentials::elevenlabs_set_api_key,
            credentials::elevenlabs_has_api_key,
            credentials::elevenlabs_delete_api_key,
            credentials::provider_set_api_key,
            credentials::provider_has_api_key,
            credentials::provider_delete_api_key,
            providers_cloud::provider_test_connection,
            elevenlabs::elevenlabs_test_connection,
            elevenlabs::elevenlabs_list_voices,
            elevenlabs::elevenlabs_list_models,
            elevenlabs::elevenlabs_synthesize,
            elevenlabs::elevenlabs_cancel,
            elevenlabs::elevenlabs_preview_voice,
            export::cancel_export,
            export::check_ffmpeg_available,
            export::export_mix_advanced,
            export::export_stems,
            plugins::plugin_list,
            plugins::plugin_install,
            plugins::plugin_uninstall,
            plugins::plugin_set_enabled,
            plugins::plugin_check_dependencies,
            plugins::plugin_run,
            diagnostics::get_diagnostics,
            project_io::save_project_file,
            project_io::open_project_file,
            project_io::save_autosave,
            project_io::load_autosave,
            project_io::clear_autosave,
            project_io::export_portable_project,
            project_io::import_portable_project,
            voice_catalog::voice_catalog,
            voice_catalog::download_voice,
            voice_catalog::cancel_voice_download,
            voice_catalog::import_piper_voice,
            extensions::list_instruments,
            extensions::install_instrument,
            extensions::run_python_preset,
            pty::pty_start,
            pty::pty_write,
            pty::pty_resize,
            shell::shell_run,
            shell::shell_restart
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            singing::shutdown(&app_handle.state::<singing::SingingState>());
            pty::shutdown(&app_handle.state::<pty::PtyState>());
            commands::shutdown_worker(&app_handle.state::<WorkerState>());
            shell::shutdown_shell(&app_handle.state::<ShellState>());
        }
    });
}
