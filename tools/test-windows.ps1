# Run from Windows with the build prerequisites documented in README.md.
[CmdletBinding()]
param([switch]$InteractiveDesktop)

$ErrorActionPreference = 'Stop'
function Invoke-FocusedTests([string[]]$Arguments) {
    $passed = $false
    $missing = @{}
    $separator = [array]::IndexOf($Arguments, '--')
    foreach ($filter in ($Arguments | Select-Object -Skip ($separator + 1))) {
        if (!$filter.StartsWith('-')) { $missing[$filter] = $true }
    }
    & cargo test --color never --locked --manifest-path launcher/Cargo.toml @Arguments | ForEach-Object {
        if ($_ -match '^test result: ok\. [1-9][0-9]* passed') { $passed = $true }
        if ($_ -match '^test (.+) \.\.\. ok$') {
            $name = $Matches[1]
            foreach ($filter in @($missing.Keys)) {
                if ($name.Contains($filter)) { $missing.Remove($filter) }
            }
        }
        Write-Output $_
    }
    if ($LASTEXITCODE -ne 0 -or !$passed) {
        throw "Windows test selection failed or matched no tests: $Arguments"
    }
    if ($missing.Count) { throw "No passing tests for: $($missing.Keys -join ', ')" }
}

Push-Location (Join-Path $PSScriptRoot '..')
$previousJars = $env:SHEEP_TEST_JARS
try {
    if (!$env:JAVA_HOME -or !(Test-Path "$env:JAVA_HOME\bin\javac.exe")) {
        throw 'Set JAVA_HOME to the JDK 17 directory.'
    }
    & .\tools\build-sheep.cmd
    if ($LASTEXITCODE -ne 0) { throw 'Windows package build failed.' }
    $package = 'build\windows\debug'
    foreach ($file in 'SheepLauncher.exe', 'jars\JavaCheck.jar', 'jars\NewLaunch.jar', 'jars\NewLaunchLegacy.jar') {
        if (!(Test-Path "$package\$file" -PathType Leaf)) { throw "Missing package file $file" }
    }
    $env:SHEEP_TEST_JARS = (Resolve-Path "$package\jars").Path
    $engine = @('-p', 'sheep-engine', '--lib')
    $desktop = @('-p', 'minecraft-workspace', '--bin', 'minecraft-workspace')
    Invoke-FocusedTests ($engine + @(
        '--', 'launch::process::windows::', 'shortcuts::', 'runtime::java::',
        'windows_runtime_', 'windows_managed_', 'windows_native_selection',
        'loader_profiles_preserve_entry_points', 'legacy_launch_and_service_fixes',
        'launch::prepare::tests::native_selection', 'runtime::java::registry::',
        'native_script_and_console_preserve_options_without_exposing_session',
        'launch_script_keeps_legacy_session_and_user_type_distinctions',
        'active_library_rediscovers_a_restored_secondary_folder',
        'active_library_tracks_additions_removals_and_completed_entries_across_roots',
        'icon_import_is_atomic_and_replacement_keeps_original_on_failure',
        'log_folders_detect_new_directories_and_preserve_unmodified_selections',
        'texture_filters_follow_game_boundaries_and_offline_traits',
        'version_catalog_rejects_wrong_loaders_projects_and_unsafe_artifacts',
        'pack_metadata_ignores_non_mods_and_respects_metadata_settings',
        'import_export_roundtrips', 'modrinth_overrides_and_technic_metadata',
        'packs::updates::', 'packs::atl::install::tests::', 'platform_fs::windows::tests::',
        'archive::export::publication_tests::', 'archive::remote::tests::',
        'copying_checks_for_cancellation_and_source_changes_between_blocks',
        'windows_arm64_requires_native_coverage_for_every_lwjgl_module',
        'windows_x86_requires_coverage_for_each_native_module',
        'windows_native_maps_validate_architecture_before_selection',
        'failed_exchange_and_reverse_rollback_report_the_preserved_paths',
        'exited_wrapper_cannot_leave_a_live_child_after_game_cleanup',
        'dropping_an_exited_game_wrapper_reaps_its_child',
        'windows_first_save_validates_inherited_permissions_before_publication',
        'mixed_case_mods_in_both_override_roots_require_consent',
        'world_import_copy_rename_export_and_data_packs_are_scoped',
        'windows_screenshot_edit_during_recycle_prevents_permanent_delete',
        'screenshot_fallback_needs_confirmation_and_unchanged_selection',
        'screenshot_preparation_rejects_replacements_and_in_place_edits',
        'latest_loader_checks_parent_hash_before_saving_and_resolves_after_restart',
        'failed_latest_loader_keeps_the_original_profile_and_can_resolve_again'
    ))
    Invoke-FocusedTests ($engine + @('windows_jvm_launch_protocol', '--', '--ignored'))
    Invoke-FocusedTests ($desktop + @(
        '--', 'backend::shortcut::', 'windows_game_', 'windows_preferences_',
        'windows_sign_in_', 'windows_language_', 'windows_taskbar_', 'windows_background_',
        'java_browse_preserves_metadata_errors_and_rejects_nonexecutables',
        'windows_picker_', 'windows_screenshot_', 'keybindings::windows_default_bindings_are_valid',
        'windows_edit_shortcuts_exclude_altgr_and_other_chords', 'windows_shortcut_reservations'
    ))
    if ($InteractiveDesktop) {
        Invoke-FocusedTests ($desktop + @('windows_webview_render', '--', '--ignored'))
        Invoke-FocusedTests ($desktop + @('windows_picker_native_multiselect_and_cancel', '--', '--ignored'))
    }
} finally {
    $env:SHEEP_TEST_JARS = $previousJars
    Pop-Location
}
