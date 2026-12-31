# SPDX-License-Identifier: GPL-3.0-only
"""Scenario registry. Every normal selection requires the signed-in preflight."""
from contextlib import nullcontext
from dataclasses import dataclass
from functools import partial
from pathlib import Path
import traceback
from typing import Callable

from ax import AXError

from . import accounts, instance_settings, java, launcher_settings, launching, mod_loaders, modpacks, workspace
from .fixture_files import preserve_workspace
from .workspace import custom_title, launcher_logs, lifetime, session_restore
from .instance_content import console_empty, log_controls, server_proxy
from .instance_management import copy_options, groups, library, creation_flow, shortcut_game
from .instance_management import delete_fallback, keyboard_navigation, creation_root, create_template, creation_icon, custom_icon, copy, group_icon, rename, restore_selection, shortcut, undo_trash
from .launching import console_upload, console_lifecycle, runtime_arguments, legacy_live, real_game
from . import settings_scroll
from .launcher_settings import active_playtime, custom_background, interface, profilers, playtime, sorting, appearance_packs, theme_controls, theme_archives, mods_toggles, mod_behavior, network_settings, console_settings, runtime_parity, service_settings, notifications
from .launching import profiler
from .launcher_settings import engine_preferences, environment_routing
from .launching import environments, environment_menus, environment_sharing
from .modpacks import archive_clients, archives, atl_options, catalog_browsing, external_packs, ftb_app_import, import_page, live_archives, managed_review, platform_archives, real_archive_import
from .accounts import avatar, offline, skins
from .accounts import instance_profile, launch_account, order
from .launching import download_failures
from .instance_content import local_content_actions, installed_pack_actions, resource_versions
from .instance_content import texture_pack_table, resource_pack_menu, mod_table, open_resource_target, resource_updates, resource_optional_dependencies, resource_dependencies, resource_bulk_queue, resource_install_loader_prompt, resource_project_details, resource_filters, resource_search_sort, download_world_data_packs, download_shader_packs, download_texture_packs, change_version_texture_packs, mod_verify_dependencies, mod_metadata_export, resource_homepage, resource_columns, sort_installed, resource_details, resource_drag_drop, archived_log_upload, screenshot_upload, server_refresh, notes_long, archived_log_refresh, reset_metadata_resource_types, world_refresh, resource_count, reset_metadata_resource_packs
from .instance_settings import help as instance_help
from .instance_settings import preferences as minecraft_preferences
from .instance_settings import hide_launcher, quick_play, window_maximized, window_layout_guards, window_concurrent, window_size, command_variables, open_global, environment_clear
from .launching import progress, running_session
from .mod_loaders import component_actions, loader_launch, local_components, version_controls
from .mod_loaders import download_all, conflicting_loaders, refresh_minecraft_catalog, version_folders, component_warnings, reload_components, recommend_lwjgl, version_open, mappings
from .java import automatic, automatic_failures, catalog_sources, global_installation, pins, download_abort, instance_download, catalog_filter_refresh, instance_detect, instance_memory_notice, instance_preferences
from .java import managed as managed_java
from .java import pressure
from .launching import account as launch_identity
from .launching import jar_mod, prelaunch_profile, profiled_wrapper, restart, signals, stop, wrapper_exit
from .workspace import bundled_tabs, application_icon, caret_blink, library_actions, clear_metadata, pane_drag, pane_regression, single_instance


@dataclass(frozen=True)
class Scenario:
    id: str
    description: str
    action: Callable
    manages_app: bool = False
    game: bool = False


def grouped_checks(action, checks, *, game=False, single_pane=False):
    """Report each assertion in a shared workflow only after the whole workflow passes."""
    def verify(ui, app):
        results = ui.workflow_results
        if action not in results:
            try:
                with archives.single_pane(ui, app) if single_pane else nullcontext():
                    action(ui, app)
            except (AssertionError, RuntimeError, TimeoutError) as error:
                results[action] = error
                raise
            results[action] = None
        elif results[action] is not None:
            raise results[action]
        else:
            print("Verified in the same workflow in this run", flush=True)
    return tuple(Scenario(key, description, verify, manages_app=True, game=game)
                 for key, description in checks)


SESSION = Scenario("accounts.saved_session", "Verify the saved default and Signed In state", accounts.exercise)
# Only compare the whole roster for read-only identity and launch checks.
PROFILE_CHECKS = {
    "accounts.offline_validation", "accounts.profile_setup", "accounts.refresh_recovery",
    "accounts.restart_sign_in", "accounts.cancel_sign_in", "accounts.instance_profile",
    "accounts.instance_profile_missing", "accounts.instance_profile_launch", "accounts.instance_profile_precedence",
    "launching.offline_name", "launching.offline", "launching.demo", "launching.no_account_prompt",
    "launching.account_reauth", "workspace.cli_offline",
}
CHOOSER = (
    Scenario("accounts.clear_default", "Sheep only: ask each time, cancel, verify pin bypass and restore",
             partial(launch_account.exercise, games=False), manages_app=True),
    Scenario("accounts.choose_once", "Sheep only: choose once and retain Ask",
             partial(launch_account.exercise, games=True, remember=False), manages_app=True, game=True),
    Scenario("accounts.pick_at_launch", "Sheep only: remember the original profile and restart",
             partial(launch_account.exercise, games=True), manages_app=True, game=True),
)
MOVES = tuple(
    Scenario("accounts.move_account_" + direction, f"Drag a saved account {direction}, restart and restore the original order",
             partial(order.exercise, direction=direction), manages_app=True)
    for direction in ("up", "down")
)


def with_pack_metadata(exercise):
    def run(ui, app):
        with mod_behavior.preferences(ui, app, ModMetadataDisabled=False):
            exercise(ui, app)
    return run


def live_skin_round_trip(ui, app):
    from .accounts import live_skin
    ui.skin_reset_result = live_skin.exercise(ui, app)


def require_skin_reset(ui, app):
    # Apply, reset and restoration share one operation to minimize public profile changes.
    if not hasattr(ui, "skin_reset_result"):
        raise RuntimeError("Skin reset and restoration were not verified in the paired scenario")
    result = ui.skin_reset_result
    del ui.skin_reset_result
    if result is not None:
        raise result


ACCOUNT_OPT_IN = (
    Scenario("accounts.refresh", "Refresh the signed-in default and verify the persisted account store",
             skins.refresh, manages_app=True),
    Scenario("accounts.skin_apply", "Apply a test skin, reset and restore the original appearance",
             live_skin_round_trip, manages_app=True),
    Scenario("accounts.skin_reset", "Require a verified reset and restoration in the same run",
             require_skin_reset, manages_app=True),
    Scenario("accounts.offline_profile", "Create, restart, reject duplicates and remove a temporary offline profile",
             offline.profile, manages_app=True),
    Scenario("accounts.skin_import_url", "Import a public sample texture by HTTPS and verify its checksum after restart",
             partial(skins.remote_import, player=False), manages_app=True),
    Scenario("accounts.skin_import_player", "Resolve the public sample player and verify its texture after restart",
             partial(skins.remote_import, player=True), manages_app=True),
)
RENAME = Scenario("instance_management.rename", "Rename and verify the original folder after restart", rename.exercise)
REAL_ARCHIVES = Scenario("modpacks.real_archive_import", "Import public archives and compare their contents after restart",
                         real_archive_import.exercise, manages_app=True)
ARCHIVE_CLIENTS = tuple(archive_clients.cases(Scenario))
CASES = (
    SESSION,
    Scenario("launching.environment_menus", "Manage saved environments and their group from the Library menus",
             environment_menus.exercise, manages_app=True),
    Scenario("launching.environment_export_guard", "Reject export through an alias to live environments",
             environment_menus.export_guard, manages_app=True),
    Scenario("launching.environment_file_guards", "Preserve replaced definitions and external group members",
             environment_menus.file_guards, manages_app=True),
    Scenario("launching.environment_groups", "Create groups with new and saved environments and verify membership after reopening",
             environment_menus.new_groups, manages_app=True),
    Scenario("launching.environment_group_failure", "Roll back a new group after an environment save fails, cancel and reopen",
             environment_menus.failed_group_save, manages_app=True),
    Scenario("launching.environment_library", "Create, disclose and launch an environment from Library",
             environments.library, manages_app=True, game=True),
    Scenario("launching.environment_remote", "Verify instance Quick Play targets an unbound guest loopback port on environment launch and restart",
             environments.remote, manages_app=True, game=True),
    Scenario("launching.environment_snapshot_quit", "Quit while copying an environment and check staging and source files on restart",
             environments.snapshot_quit, manages_app=True, game=True),
    Scenario("launching.environment_players", "Launch, recover and stop an isolated pair, then focus three wrapped clients in one tab",
             environments.players, manages_app=True, game=True),
    Scenario("launching.environment_sharing", "Export without account choices and accept or edit independent imported drafts",
             environment_sharing.exercise, manages_app=True),
    Scenario("launching.environment_definitions", "Preview enabled Accounts in each layout, autosave, reopen, duplicate and delete an environment",
             environments.definitions, manages_app=True),
    Scenario("workspace.quit", "Quit with Launcher Settings open, relaunch, and repeat after closing and reopening Settings",
             workspace.quit_with_settings, manages_app=True),
    Scenario("workspace.close_window", "Close and reopen the main window with Settings open, then persist edits from the last window",
             lifetime.exercise, manages_app=True),
    Scenario("workspace.fullscreen_tab_bar", "Reveal and hide fullscreen controls, exit through AX and verify the window and tabs",
             lifetime.fullscreen_tabs, manages_app=True),
    Scenario("workspace.fullscreen", "Minimize and restore the library in both modes and check that Settings cannot minimize",
             lifetime.minimize, manages_app=True),
    Scenario("workspace.caret_blink", "Check shared caret blinking, editing resets and focus transitions", caret_blink.exercise, manages_app=True),
    Scenario("workspace.activate_existing", "Check startup forwarding, activation, concurrent senders and the primary PID",
             single_instance.activate, manages_app=True),
    Scenario("workspace.cli_help", "Check help aliases without opening a launcher or data directory",
             partial(single_instance.information, help_text=True), manages_app=True),
    Scenario("workspace.cli_version", "Compare version aliases and check that they exit before startup",
             partial(single_instance.information, help_text=False), manages_app=True),
    Scenario("workspace.package_relocation", "Check relocated app and standalone CLI, activation and bundled Java helpers",
             single_instance.package_relocation, manages_app=True, game=True),
    Scenario("workspace.package_launch_bundle", "Launch a signed-in game from a moved app bundle and verify automatic quit",
             partial(single_instance.package_launch, standalone=False), manages_app=True, game=True),
    Scenario("workspace.package_launch_standalone", "Launch a signed-in game from a moved standalone launcher and verify automatic quit",
             partial(single_instance.package_launch, standalone=True), manages_app=True, game=True),
    Scenario("workspace.cli_alive", "Check the opt-in startup marker and preserve it during activation",
             single_instance.startup_marker, manages_app=True),
    Scenario("workspace.cli_data_dir", "Open the enrolled data directory by relative path and forward aliases",
             single_instance.data_directory, manages_app=True),
    *grouped_checks(single_instance.show_instance, (
        ("workspace.cli_show_instance", "Open a specific instance editor at startup and via forwarding without launching"),
        ("workspace.forward_disconnect", "Drop a disconnected local client request and handle the next activation without opening a stale editor"),
    )),
    *grouped_checks(single_instance.visible_launch, (
        ("workspace.cli_launch", "Cold launch a specific instance by ID and verify the signed-in game"),
        ("workspace.cli_show_window", "Keep the launcher visible for one signed-in game without changing saved preferences"),
    ), game=True),
    Scenario("workspace.env_data_root", "Check the enrolled data root, command line precedence and invalid environment rejection",
             single_instance.env_data_root, manages_app=True),
    Scenario("workspace.cli_import", "Start Sheep from relative archive paths and URLs, cancel drafts and verify an accepted pack after restart",
             single_instance.cli_import, manages_app=True),
    Scenario("workspace.link_launcher_import", "Check launcher query and path imports, confirmation and invalid targets",
             single_instance.link_launcher_import, manages_app=True),
    Scenario("workspace.forward_import", "Check forwarded archives, local resources and exact Modrinth projects, and verify a pack after restart",
             single_instance.forward_import, manages_app=True),
    Scenario("workspace.forward_launch_validation", "Check missing instance, profile and world feedback without starting Minecraft",
             single_instance.forward_launch_validation, manages_app=True),
    Scenario("workspace.forward_startup_recovery", "Reject work until the engine opens and honor the startup marker after Retry",
             single_instance.failed_startup_recovery, manages_app=True),
    Scenario("workspace.forward_final_exit", "Honor an accepted editor request when the last game exits with auto-quit enabled",
             partial(stop.quit_after_game, forwarded=True), manages_app=True, game=True),
    Scenario("workspace.forward_failed_recovery", "Repair an invalid library root without replaying a rejected launch",
             single_instance.failed_launch_recovery, manages_app=True),
    *grouped_checks(single_instance.forward_launch, (
        ("workspace.forward_launch", "Forward signed-in profile, world and loopback server launches to one running Sheep"),
        ("workspace.cli_profile", "Verify the chosen secondary profile inside the launched game"),
        ("workspace.cli_server", "Verify loopback server priority over an invalid world and stop the client"),
        ("workspace.cli_world", "Enter the requested synthetic world, save and release the session lock"),
    ), game=True, single_pane=True),
    *grouped_checks(partial(single_instance.forward_launch, temporary=True), (
        ("workspace.cli_offline", "Check temporary player names in the world and loopback clients without changing the saved profile"),
    ), game=True, single_pane=True),
    *copy_options.cases(Scenario),
    *groups.cases(Scenario),
    *library.cases(Scenario),
    *creation_flow.scenarios(Scenario),
    Scenario("accounts.offline_validation", "Validate offline names and cancel without saving",
             offline.validation, manages_app=True),
    *(Scenario("accounts.skin_" + key, description, partial(skins.exercise, case=case), manages_app=True)
      for key, case, description in (
          ("import_file", "file", "Import a synthetic skin and verify persistence"),
          ("import_file_invalid", "file_invalid", "Reject invalid skin data"),
          ("import_url_invalid", "url_invalid", "Cancel and reject invalid skin URLs"),
          ("import_player_invalid", "player_invalid", "Cancel and reject invalid player names"),
          ("rename", "rename", "Rename a synthetic local skin and verify persistence"),
          ("rename_quit", "rename_quit", "Quit between a local skin rename and index save, then reopen the result"),
          ("delete", "delete", "Cancel then confirm synthetic skin deletion"),
          ("export", "export", "Cancel then export a synthetic local skin, verify its exact bytes and reopen"),
          ("apply_cancel", "apply_cancel", "Cancel skin upload without changing the profile"),
          ("reset_cancel", "reset_cancel", "Cancel skin reset without changing the profile"),
      )),
    *ACCOUNT_OPT_IN,
    *CHOOSER,
    *MOVES,
    Scenario("accounts.instance_profile", "Pin a saved profile, reopen the instance and restore inheritance",
             partial(instance_profile.exercise, mode="settings"), manages_app=True),
    Scenario("accounts.instance_profile_missing", "Reject an unavailable pin and recover through launcher inheritance",
             partial(instance_profile.exercise, mode="missing"), manages_app=True),
    Scenario("accounts.instance_profile_launch", "Verify the actual player after restarting with a saved instance profile",
             partial(instance_profile.exercise, mode="launch"), manages_app=True, game=True),
    Scenario("accounts.instance_profile_precedence", "A primary shortcut overrides a secondary instance pin",
             partial(instance_profile.exercise, mode="precedence"), manages_app=True, game=True),
    *(Scenario(f"launching.legacy_live_{mode}", "Probe the shipped legacy handler against the live " + mode + " service",
               partial(legacy_live.exercise, mode=mode), manages_app=True, game=True)
      for mode in ("skin", "cape", "join")),
    Scenario("launching.console_pane", "Persist the General console preference and open both kinds of archived log in a workspace pane or inline",
             launcher_logs.routing, manages_app=True),
    Scenario("launching.console_in_game_crash", "Verify console policy after Minecraft’s in-game debug crash",
             real_game.in_game_crash, manages_app=True, game=True),
    Scenario("launching.console_show_on_launch", "Verify automatic Logs visibility during a held launch",
             console_lifecycle.show_on_launch, manages_app=True, game=True),
    Scenario("launching.console_show_on_error", "Verify automatic Logs visibility after a synthetic failed launch",
             console_lifecycle.show_on_error, manages_app=True, game=True),
    Scenario("launching.console_hook_start", "Show the process startup reason only with command output enabled",
             console_lifecycle.hook_start, manages_app=True, game=True),
    *grouped_checks(console_lifecycle.command_output, (
        ("launching.console_command_output", "Check command output on and off while retaining launch status and failure"),
        ("launching.console_log4j", "Read a split XML event with quoted tags between plain console messages"),
    ), game=True, single_pane=True),
    *(Scenario("launching." + action, description, partial(console_lifecycle.live_output, action=action),
               manages_app=True, game=True)
      for action, description in (
          ("console_clear", "Clear the live buffer, check disabled controls and capture subsequent output"),
          ("console_copy", "Compare copied console output to the exact synthetic lines inside the guest"),
          ("console_search", "Find two live matches in both directions and wrap across the boundaries"),
          ("console_follow", "Pause and resume capture during a held command without replaying skipped lines"),
          ("failure", "Retain the final unterminated diagnostic, exit code and reason after a failed command"),
      )),
    *grouped_checks(console_lifecycle.auto_close, (
        ("launching.console_auto_close", "Verify whether the Logs editor closes after normal Minecraft exit"),
        ("launching.console_open", "Open the live Logs window and find launcher and Minecraft output"),
    ), game=True),
    Scenario("launching.quit_after_game", "Wait for post-exit completion, quit and reopen after the last game exits",
             stop.quit_after_game, manages_app=True, game=True),
    *grouped_checks(download_failures.exercise, (
        ("launching.download_failures", "Inspect and copy failed launch downloads, then cancel a delayed launch"),
        ("workspace.network_failure", "Check the failed files, individual HTTP status codes and sanitized report"),
        ("workspace.copy_failed_url", "Compare each copied URL and a multiple selection with the local requests"),
        ("workspace.network_retry", "Retry only the failed requests, abort the job and verify the remaining cache"),
    ), game=True),
    *grouped_checks(stop.exercise, (
        ("launching.stop_confirmation", "Cancel then confirm Force Stop against a single live client"),
        ("launching.stop", "Verify confirmed Stop releases the Java process, game log and sidebar action"),
    ), game=True),
    Scenario("launcher_settings.nested_scroll", "Scroll the theme carousel, icon list and preview independently", settings_scroll.launcher, manages_app=True),
    Scenario("instance_settings.nested_scroll", "Scroll saved Quick Play destinations independently", settings_scroll.instance, manages_app=True),
    Scenario("launcher_settings.glass_controls", "Check Glass scope, inactive tab colors, slider visibility, bounds, live transparency and restart", theme_controls.glass_controls, manages_app=True),
    Scenario("launcher_settings.rex_presets", "Check Merino Dark Settings, Rex preset persistence, tab colors and pane headers", theme_controls.rex_presets, manages_app=True),
    Scenario("launcher_settings.compact_editor", "Edit, reset, save and reopen a four-color Sheep theme", theme_controls.compact_editor, manages_app=True),
    Scenario("launching.restart_running", "Cancel then confirm a restart and verify the replacement Java owner",
             stop.restart_running, manages_app=True, game=True),
    Scenario("launching.restart", "Restart from the launch pane, sidebar and editor, then cancel or report failure",
             restart.exercise, manages_app=True, game=True),
    Scenario("launching.prelaunch_profile_reload", "Preserve and resolve an external component profile after the pre-launch command",
             prelaunch_profile.exercise, manages_app=True, game=True),
    *grouped_checks(partial(prelaunch_profile.exercise, case="malformed"), (
        ("launching.prelaunch_profile_invalid", "Reject and preserve a malformed profile written by the pre-launch command"),
        ("launching.validation", "Report the malformed instance profile before any game launch"),
    ), game=True),
    Scenario("launching.prelaunch_profile_nonregular", "Refuse a named pipe in place of the component list without blocking shutdown",
             prelaunch_profile.nonregular, manages_app=True, game=True),
    Scenario("launching.shutdown_signals", "Interrupt pending commands and quit a wrapped client on a termination signal",
             signals.exercise, manages_app=True, game=True),
    Scenario("launching.wrapper_exit", "Check closed wrapper input, exit status, post-exit and redacted launch details",
             wrapper_exit.exercise, manages_app=True, game=True),
    Scenario("launching.profiler_wrapper_exit", "Require a live Java client before attaching the selected profiler",
             profiled_wrapper.exercise, manages_app=True, game=True),
    Scenario("launching.wrapper_spawn_failure", "Check Fatal severity when an executable wrapper cannot start",
             partial(command_variables.wrapper_missing, spawn_failure=True), manages_app=True, game=True),
    Scenario("launching.asset_index_recovery", "Reject an unsafe index, then retry the transfer and repair only the tagged cache entry",
             partial(runtime_arguments.asset_paths, recovery=True), manages_app=True, game=True),
    Scenario("launching.asset_paths", "Resolve virtual and mapped assets in the pre-launch command, wrapper and post-exit hook",
             runtime_arguments.asset_paths, manages_app=True, game=True),
    Scenario("launching.jar_mod_paths", "Verify the temporary modded JAR and native paths through post-exit and cleanup",
             jar_mod.exercise, manages_app=True, game=True),
    Scenario("launching.window_preferences_nonregular", "Reject a named pipe in place of window preferences before starting Minecraft",
             partial(prelaunch_profile.nonregular, options=True), manages_app=True, game=True),
    Scenario("launching.latest_dependency_recovery", "Preserve conflicting replacement profiles when applying Use Latest",
             partial(prelaunch_profile.latest, conflict=True), manages_app=True, game=True),
    Scenario("launching.prelaunch_profile_latest", "Reapply the selected release channel after a profile change", prelaunch_profile.latest, manages_app=True, game=True),
    Scenario("launching.prelaunch_profile_java", "Check the pinned Java again against the updated profile's Java requirement",
             partial(prelaunch_profile.exercise, case="java"), manages_app=True, game=True),
    Scenario("launcher_settings.theme_zip_import", "Select color and icon theme ZIPs and verify installed contents and active selections after restart", theme_archives.exercise, manages_app=True),
    Scenario("launcher_settings.theme_controls", "Render custom packs, cancel native dialogs and guard concurrent edits", theme_controls.exercise, manages_app=True),
    Scenario("launching.progress", "Observe aggregate download progress through signed-in client startup",
             progress.completion, manages_app=True, game=True),
    Scenario("launching.subtask_progress", "Observe determinate and indeterminate tasks and verify the completed library files",
             progress.completion, manages_app=True, game=True),
    Scenario("launching.prepare", "Verify completed library transfers and a signed-in Minecraft startup",
             progress.completion, manages_app=True, game=True),
    Scenario("launching.cancel", "Cancel ongoing launch downloads and check for partial library files",
             partial(progress.exercise, mode="cancel"), manages_app=True, game=True),
    Scenario("workspace.close_pending_game", "Cancel and confirm a pane close during gated launch downloads",
             partial(progress.exercise, mode="close_pane"), manages_app=True, game=True),
    Scenario("launching.progress_failure", "Dismiss preparation progress after a failed download and verify the cache",
             partial(progress.exercise, mode="failure"), manages_app=True, game=True),
    Scenario("launching.offline_name", "Validate temporary names and cancel without creating a profile or launching",
             launch_identity.validation, manages_app=True, game=True),
    Scenario("launching.no_account_prompt", "Cancel and accept a synthetic sign-in offer, then cancel Microsoft login",
             partial(launch_identity.recovery, action="signIn"), manages_app=True, game=True),
    Scenario("launching.account_reauth", "Cancel and accept synthetic account reauthentication, then cancel Microsoft login",
             partial(launch_identity.recovery, action="reauthenticate"), manages_app=True, game=True),
    Scenario("launching.demo", "Cancel, validate and launch a one-time demo with a temporary player name",
             partial(launch_identity.offline, demo=True), manages_app=True, game=True),
    Scenario("launching.offline", "Verify a temporary name in a real non-demo game and no saved profile",
             launch_identity.offline, manages_app=True, game=True),
    Scenario("launching.launch_control", "Selected instance shows launch and edit controls", launching.launch_control, manages_app=True),
    Scenario("launching.launch_availability", "Check Launch with an empty library, an eligible selection and a temporary external lock",
             running_session.availability, manages_app=True),
    *grouped_checks(running_session.exercise, (
        ("launching.online", "Verify the active Microsoft profile in a fresh, signed-in game"),
        ("launching.background_launch", "Select a different instance and verify its controls while Minecraft stays active"),
        ("launching.running_status", "Verify Running, Show Game and Stop, then Launch after normal exit"),
        ("launching.show_running", "Show the original running client from its library entry"),
        ("launching.prevent_duplicate", "Forward a duplicate launch and verify the same launcher and game process"),
    ), game=True),
    Scenario("launching.profiler", "Hold VisualVM launch, verify helper arguments and continue a real client", partial(profiler.exercise, tool="jvisualvm"), manages_app=True, game=True),
    Scenario("instance_settings.post_exit", "Quit Sheep with a live client and verify the saved post-exit command runs once", stop.post_exit, manages_app=True, game=True),
    Scenario("instance_settings.wrapper", "Verify profiler targeting and clean exits with waiting and delayed nested wrappers", profiler.wrappers, manages_app=True, game=True),
    Scenario("launching.profiler_replaced_folder", "Reject a profiler choice after a same-UUID folder replacement", profiler.replaced_folder, manages_app=True),
    Scenario("launching.profiler_cancel", "Hold JProfiler launch and cancel while preserving the saved profiler", partial(profiler.exercise, tool="jprofiler"), manages_app=True, game=True),
    Scenario("launching.profiler_failure", "Report a missing or failing profiler helper and release the instance", profiler.failures, manages_app=True, game=True),
    Scenario("launcher_settings.theme_editor_window", "Open and cancel the Sheep Theme Editor", launcher_settings.theme_editor, manages_app=True),
    *(case for key, mode in (("name", "Name"), ("last_launch", "LastLaunch"), ("playtime", "Playtime"))
      for case in grouped_checks(partial(sorting.exercise, mode=mode), (
          ("instance_management.sort_" + key, "Check library ordering and restart for " + mode),
          ("launcher_settings.sort_by_" + key, "Dismiss the sort menu, choose " + mode + " and verify saved preferences"),
      ))),
    Scenario("launcher_settings.application_theme", "Select and reload Sheep colors and reject foreign definitions", partial(appearance_packs.exercise, icons=False), manages_app=True),
    Scenario("launcher_settings.icon_theme", "Apply Sheep icon themes on selection, verify restart and reject foreign packs", partial(appearance_packs.exercise, icons=True), manages_app=True),
    Scenario("launcher_settings.environment_routing", "Open and reuse Settings without replacing a New Environment draft",
             environment_routing.exercise, manages_app=True),
    Scenario("launcher_settings.apply", "Quit with overlapping settings edits, verify the latest value on disk and after restart", profilers.save_on_quit, manages_app=True),
    Scenario("launcher_settings.general", "Open sorting and rename preferences", launcher_settings.general),
    Scenario("launcher_settings.mods_and_modpacks_toggles", "Verify all seven Mods and Modpacks settings switches and preference persistence", mods_toggles.exercise, manages_app=True),
    *(Scenario(f"launcher_settings.{mode}", description, partial(network_settings.exercise, mode=mode),
               manages_app=True, game=mode != "concurrent_tasks")
      for mode, description in (
          ("concurrent_tasks", "Persist task concurrency and measure the peak of synthetic server checks"),
          ("concurrent_downloads", "Persist download concurrency and measure simultaneous loopback requests"),
          ("network_retry_limit", "Persist retry limits and count loopback failures and retries"),
          ("network_timeout", "Persist HTTP timeout and measure loopback disconnects"),
      )),
    Scenario("launcher_settings.minecraft_resource_management", "Validate and reload global resource limits and switches",
             runtime_parity.resource_management, manages_app=True),
    Scenario("launcher_settings.double_click_edit", "Enable editing on double-click, reload the toggle and disable it again",
             engine_preferences.double_click_edit, manages_app=True),
    *engine_preferences.cases(grouped_checks),
    Scenario("launcher_settings.minecraft_legacy_online_fixes", "Save and reload the global legacy online fixes switch",
             runtime_parity.legacy, manages_app=True),
    *grouped_checks(runtime_parity.native, tuple(
        ("launcher_settings.minecraft_" + suffix, label)
        for library in runtime_parity.NATIVES
        for suffix, label in (
            ("use_system_" + library.lower(), f"Enable and disable the global {library} library override"),
            (library.lower() + "_path", f"Set and reload the global {library} library path"),
        )
    )),
    *grouped_checks(runtime_parity.environment, (
        ("launcher_settings.environment_add", "Add two global environment variables and discard an incomplete entry"),
        ("launcher_settings.environment_name", "Reject a duplicate name, rename and verify after restart"),
        ("launcher_settings.environment_value", "Write a new variable value and verify persistence without exposing it in AX"),
        ("launcher_settings.environment_remove", "Remove a saved variable while preserving its neighbor"),
        ("launcher_settings.environment_clear", "Cancel and confirm clearing all global environment variables"),
    )),
    *grouped_checks(runtime_parity.console_switches, (
        ("launcher_settings.minecraft_open_console", "Set and reload the console opening preference"),
        ("launcher_settings.minecraft_console_on_error", "Set and reload the console preference for crashes"),
        ("launcher_settings.minecraft_close_console", "Set and reload the console preference for a normal exit"),
    )),
    Scenario("launcher_settings.notification_position", "Select, persist and apply a Settings popup position", notifications.position, manages_app=True),
    Scenario("launcher_settings.services_open", "Check Services API hints and the disabled CurseForge field", service_settings.services_open, manages_app=True),
    *(Scenario(f"launcher_settings.proxy_{mode}", title, partial(service_settings.proxy_mode, kind=kind), manages_app=True)
      for mode, kind, title in (
          ("open", None, "Inspect proxy choices and dismiss without changing proxy settings"),
          ("system", "Default", "Select the system proxy and preserve disabled manual settings after restart"),
          ("none", "None", "Disable manual proxy use and keep the saved address and authentication"),
          ("socks5", "SOCKS5", "Select and reopen the SOCKS5 proxy settings"),
          ("http", "HTTP", "Select and reopen the HTTP proxy settings"),
      )),
    *(Scenario(f"launcher_settings.proxy_{mode}", title, partial(service_settings.proxy_edit, key=key), manages_app=True)
      for mode, key, title in (
          ("address", "ProxyAddr", "Reject a blank proxy host and persist a valid host"),
          ("port", "ProxyPort", "Reject an out-of-range proxy port and save the upper bound"),
          ("username", "ProxyUser", "Save and reload a synthetic proxy username"),
          ("password", "ProxyPass", "Check a synthetic proxy password stays private in AX and persists locally"),
      )),
    *(Scenario(f"launcher_settings.{mode}", f"Validate, normalize and persist the {label.lower()}",
               partial(service_settings.server_override, key=key, label=label, url=url), manages_app=True)
      for mode, key, label, url in (
          ("metadata_url", "MetaURLOverride", "Metadata server URL", "http://fixture.invalid/meta"),
          ("assets_url", "ResourceURLOverride", "Assets server URL", "http://127.0.0.1:1/assets"),
          ("legacy_fml_url", "LegacyFMLLibsURLOverride", "Legacy FML libraries server URL", "https://fixture.invalid/legacy"),
      )),
    *grouped_checks(service_settings.user_agent_default, (
        ("launcher_settings.user_agent", "Save a custom user agent with the version placeholder and reopen Services"),
        ("launcher_settings.user_agent_default", "Clear the custom user agent and show the built-in default"),
    )),
    Scenario("launcher_settings.saved_server_urls", "Restore invalid stored service URLs and clear the legacy assets override", service_settings.saved_server_urls, manages_app=True),
    Scenario("launcher_settings.paste_mclogs", "Use mclo.gs for retired paste providers and discard incompatible overrides", service_settings.provider, manages_app=True),
    Scenario("launcher_settings.paste_base_url", "Reject an invalid paste URL and persist a valid override", service_settings.base_url, manages_app=True),
    Scenario("launcher_settings.paste_base_default", "Restore the default paste URL and show it as a placeholder", service_settings.base_default, manages_app=True),
    *(Scenario(f"launcher_settings.{mode}", f"Restore the default {label.lower()} and show it as a placeholder",
               partial(service_settings.server_default, key=key, label=label, default=default), manages_app=True)
      for mode, key, label, default in (
          ("metadata_default", "MetaURLOverride", "Metadata server URL", "https://meta.prismlauncher.org/v1/"),
          ("assets_default", "ResourceURLOverride", "Assets server URL", "https://resources.download.minecraft.net/"),
          ("legacy_fml_default", "LegacyFMLLibsURLOverride", "Legacy FML libraries server URL", "https://files.prismlauncher.org/fmllibs/"),
      )),
    Scenario("launcher_settings.console_open", "Find the Console controls and preview on General", console_settings.console_open, manages_app=True),
    Scenario("launcher_settings.console_history_limit", "Validate, save and reopen the console history line limit",
             console_settings.history_limit, manages_app=True),
    *grouped_checks(console_settings.overflow_stop, (
        ("launcher_settings.console_overflow_stop", "Verify stop-on-overflow and rolling capture with synthetic live output"),
        ("launching.console_limits", "Check early and late live markers under two limits and both overflow modes"),
    ), game=True, single_pane=True),
    Scenario("launcher_settings.console_font", "Set an installed console font and verify persistence after restart",
             console_settings.font_family, manages_app=True),
    Scenario("launcher_settings.console_font_size", "Validate, save and reopen the console font size",
             console_settings.font_size, manages_app=True),
    Scenario("launcher_settings.console_preview", "Verify console preview changes as font preferences change",
             console_settings.preview, manages_app=True),
    Scenario("launcher_settings.mod_download_baseline", "Install a mod and its required dependencies with provider metadata",
             mod_behavior.mod_downloads, manages_app=True),
    Scenario("launcher_settings.mod_metadata", "Check archive indexing with provider metadata enabled and disabled",
             partial(mod_behavior.mod_downloads, metadata=False), manages_app=True),
    Scenario("launcher_settings.mod_dependencies", "Install verified required dependencies and leave them manual with automatic dependency resolution disabled",
             partial(mod_behavior.mod_downloads, automatic_dependencies=False), manages_app=True),
    Scenario("launcher_settings.mod_incompatibilities", "Show warnings only when incompatible reporting and provider metadata are enabled",
             mod_behavior.incompatibilities, manages_app=True),
    Scenario("launcher_settings.modpack_update_prompt", "Keep explicit managed pack update confirmation with duplicate prompts disabled",
             partial(mod_behavior.update_prompt, skip=True), manages_app=True),
    *(Scenario(f"launcher_settings.duplicate_pack_prompt_{state}", "Check duplicate local packs with the skip prompt preference on and off",
               partial(mod_behavior.duplicate_pack_prompt, skip=state == "on"), manages_app=True) for state in ("off", "on")),
    Scenario("launcher_settings.duplicate_catalog_update", "Update a matching Modrinth project, then cancel a same-version duplicate",
             mod_behavior.duplicate_catalog_update, manages_app=True),
    Scenario("launcher_settings.download_on_creation", "Compare creation with and without the client download, without launching Minecraft",
             mod_behavior.creation_downloads, manages_app=True),
    *(Scenario(f"launcher_settings.{tool}_{mode}", f"{title} {description}",
               partial(profilers.exercise, tool=tool, mode=mode), manages_app=True)
      for tool, title in (("jprofiler", "JProfiler"), ("visualvm", "VisualVM"))
      for mode, description in (("path", "preserves typed paths after restart"),
                                ("check", "validates synthetic installs without rewriting the path"),
                                ("browse", "can cancel, reject or accept a native selection"))),
    Scenario("instance_management.active_playtime", "Refresh the running total and sort order, then save elapsed seconds once",
             active_playtime.exercise, manages_app=True, game=True),
    Scenario("instance_management.total_playtime", "Sum all three instances across restart and hide a zero total", playtime.aggregate, manages_app=True),
    Scenario("instance_management.playtime", "Check duration formatting in Overview and confirm the sidebar and card tooltip omit playtime", playtime.formatting, manages_app=True),
    Scenario("accounts.profile_setup", "Check profile name availability, cancel and confirm using synthetic sign-in replies",
             launch_identity.profile_setup, manages_app=True),
    *grouped_checks(launch_identity.refresh_recovery, (
        ("accounts.refresh_recovery", "Cancel and retry synthetic refresh errors and recover the selected secondary profile"),
        ("accounts.restart_sign_in", "Retry a failed synthetic sign-in and verify the new challenge controls"),
        ("accounts.cancel_sign_in", "Cancel the pending synthetic challenge and return to the same account manager"),
    )),
    *grouped_checks(avatar.exercise, (
        ("accounts.account_avatar", "Verify account avatar rendering and read-only account controls"),
        ("accounts.open_manager", "Open Manage Accounts and inspect both add controls without starting sign-in"),
        ("accounts.list_profiles", "Compare saved profile rows and the signed-in default across restart"),
    )),
    *grouped_checks(skins.preview, (
        ("accounts.appearance_open", "Open the signed-in profile's appearance view and inspect its Skins tab"),
        ("accounts.skin_library", "Pick a local fixture from the skin gallery and reopen it after restart"),
        ("accounts.skin_model", "Toggle Classic and Slim in preview without applying either model"),
        ("accounts.skin_preview", "Rotate the synthetic preview with arrow keys and restore its original view with Home"),
    )),
    *grouped_checks(skins.skin_folder, (
        ("accounts.skin_folder", "Open the local skins folder in Finder and verify its actual destination"),
        ("workspace.skins_folder", "Check the wardrobe folder points to the active local gallery"),
    )),
    Scenario("launcher_settings.minecraft_open", "Open global game window controls", launcher_settings.minecraft),
    Scenario("instance_content.mod_install_subset", "Install only the checked root from two reviewed mods", mod_table.subset, manages_app=True),
    Scenario("instance_content.mod_metadata_reset", "Reset metadata for mods", partial(reset_metadata_resource_types.exercise, kind="mods"), manages_app=True),
    Scenario("instance_content.reset_metadata_core_mods", "Reset metadata for core mods", partial(reset_metadata_resource_types.exercise, kind="core_mods"), manages_app=True),
    Scenario("instance_content.reset_metadata_nil_mods", "Reset metadata for nil mods", partial(reset_metadata_resource_types.exercise, kind="nil_mods"), manages_app=True),
    Scenario("instance_content.reset_metadata_shader_packs", "Reset metadata for shader packs", with_pack_metadata(partial(reset_metadata_resource_types.exercise, kind="shader_packs")), manages_app=True),
    Scenario("instance_content.reset_metadata_texture_packs", "Reset metadata for texture packs", with_pack_metadata(partial(reset_metadata_resource_types.exercise, kind="texture_packs")), manages_app=True),
    Scenario("instance_content.list_global_data_packs", "Show the global data packs page only when enabled for the instance", resource_drag_drop.global_data_pack_visibility, manages_app=True),
    Scenario("instance_content.reset_metadata_data_packs", "Reset metadata for data packs", partial(reset_metadata_resource_types.exercise, kind="data_packs"), manages_app=True),
    Scenario("instance_content.reset_metadata_world_data_packs", "Reset metadata for world data packs", partial(reset_metadata_resource_types.exercise, kind="world_data_packs"), manages_app=True),
    Scenario("instance_content.list_texture_packs", "Check modern, legacy and unsupported navigation plus the installed texture pack table", texture_pack_table.listing, manages_app=True),
    Scenario("instance_content.local_remove_texture_packs", "Cancel or confirm the removal of a legacy texture pack", texture_pack_table.removal, manages_app=True),
    Scenario("instance_content.list_resource_packs", "Refresh changed pack files in place and verify filtering and row padding", resource_pack_menu.listing, manages_app=True),
    Scenario("instance_content.mod_replacement", "Reject a byte-identical replacement during mod removal confirmation", mod_table.replacement, manages_app=True),
    Scenario("instance_content.local_remove_resource_packs", "Reveal the selected pack and cancel or confirm both removal controls", resource_pack_menu.removal, manages_app=True),
    Scenario("instance_content.change_version_resource_packs", "Cancel and replace an installed pack with a verified backup", with_pack_metadata(resource_pack_menu.replacement), manages_app=True),
    Scenario("instance_content.download_resource_packs", "Install only the checked pack with a verified archive", with_pack_metadata(partial(resource_bulk_queue.exercise, subset=True)), manages_app=True),
    Scenario("instance_content.reset_metadata_resource_packs", "Reset update metadata for selected resource packs", with_pack_metadata(reset_metadata_resource_packs.exercise), manages_app=True),
    Scenario("instance_content.notes_view", "Read and copy long notes, and refuse excessively large notes", partial(notes_long.exercise, view=True), manages_app=True),
    Scenario("instance_content.notes_edit", "Save multiline Unicode notes and reject external changes", notes_long.exercise, manages_app=True),
    Scenario("launching.console_bottom", "Return the running console to the final line after a search",
             log_controls.console_bottom, manages_app=True, game=True),
    Scenario("launching.console_font", "Verify stored font family and size in the rendered live console after restart",
             log_controls.console_font, manages_app=True, game=True),
    Scenario("launching.console_wrap", "Compare live line wrapping with the saved preference off and on",
             log_controls.console_wrap, manages_app=True, game=True),
    Scenario("launching.console_fatal_color", "Check a real command failure against distinct Error, Fatal and launcher colors",
             log_controls.console_fatal_color, manages_app=True, game=True),
    Scenario("launching.console_colors", "Verify live warning and error colors after toggling the saved preference",
             log_controls.console_colors, manages_app=True, game=True),
    Scenario("instance_content.archived_log_follow", "Pause polling and recover from an unavailable archive",
             log_controls.archived_log_follow, manages_app=True),
    Scenario("instance_content.archived_log_bottom", "Jump back to the last archived line after finding the first",
             log_controls.archived_log_bottom, manages_app=True),
    Scenario("instance_content.archived_log_wrap", "Compare archived wrapping after restarting with both preferences",
             log_controls.archived_log_wrap, manages_app=True),
    Scenario("instance_content.archived_log_colors", "Verify archived severity colors after restart",
             log_controls.archived_log_colors, manages_app=True),
    Scenario("instance_content.archived_log_search", "Cycle through archived matches, clear search and reopen",
             log_controls.archived_log_search, manages_app=True),
    Scenario("instance_content.archived_log_copy", "Compare the full copied archive inside the guest after finding one line",
             log_controls.archived_log_copy, manages_app=True),
    *grouped_checks(log_controls.archived_log_delete, (
        ("instance_content.archived_log_delete", "Cancel, reject a replaced selection, refresh, then confirm deletion"),
        ("instance_content.archived_logs_clean", "Verify a selected pair in Trash and preserve a third archive across restart"),
    )),
    *grouped_checks(log_controls.archived_log_same_name, (
        ("instance_content.archived_log_same_name", "Read and delete the intended archive when three folders have the same log name"),
        ("instance_content.open_archived_logs", "Read distinct logs from the game root, logs and crash reports folders"),
    )),
    Scenario("launching.console_upload", "Confirm a live snapshot against a loopback paste service", console_upload.exercise, manages_app=True, game=True),
    Scenario("instance_content.archived_log_upload", "Confirm an anonymized synthetic log to a loopback-only paste fixture", archived_log_upload.exercise, manages_app=True),
    Scenario("instance_content.screenshot_upload", "Confirm synthetic images and a local album against a loopback-only fixture", screenshot_upload.exercise, manages_app=True),
    Scenario("instance_content.console_empty", "Check centered Console and log artwork, filtering and empty reader recovery",
             console_empty.exercise, manages_app=True),
    *grouped_checks(archived_log_refresh.exercise, (
        ("instance_content.archived_log_read", "Read original content from both plain and gzip log files"),
        ("instance_content.archived_log_refresh", "Reload plain and compressed archived logs and recover after a missing file"),
    )),
    Scenario("instance_content.server_status", "Inspect loopback status, icon, players, and latency", partial(server_refresh.exercise, status_only=True), manages_app=True),
    Scenario("instance_content.server_proxy", "Check saved server status through HTTP and SOCKS5 and refuse direct retries",
             server_proxy.exercise, manages_app=True),
    Scenario("instance_content.server_refresh", "Refresh a changed loopback server list and status", server_refresh.exercise, manages_app=True),
    *(Scenario("instance_content." + case, "Verify native Add Local for " + kind, partial(resource_drag_drop.local_add, kind=kind), manages_app=True)
      for case, kind in (("local_add_resource_packs", "resource_packs"), ("local_add_mods", "mods"),
                         ("local_add_coremods", "core_mods"), ("local_add_nilmods", "nil_mods"),
                         ("local_add_shader_packs", "shader_packs"), ("local_add_texture_packs", "texture_packs"),
                         ("local_add_global_data_packs", "data_packs"), ("world_data_pack_add", "world_data_packs"))),
    Scenario("instance_content.open_resource_target", "Validate a compatible import target before copying an OS-opened resource", open_resource_target.exercise, manages_app=True),
    Scenario("workspace.drop_resource", "Drop local resources and a pack together, cancel drafts and verify confirmed copies after restart", open_resource_target.drop_resource, manages_app=True),
    Scenario("workspace.open_file_event", "Receive resource documents through macOS LaunchServices", open_resource_target.exercise, manages_app=True),
    *(Scenario("instance_content.update_" + kind, "Review and apply an update to " + kind.replace("_", " "),
               with_pack_metadata(partial(resource_updates.type_update, kind=kind))
               if kind in ("resource_packs", "shader_packs", "texture_packs")
               else partial(resource_updates.type_update, kind=kind), manages_app=True)
      for kind in resource_updates.TYPES),
    *(Scenario("instance_content." + key, "Choose update scope, channel and provider and review checked files", resource_updates.selection_and_review, manages_app=True)
      for key in ("resource_release_channels", "resource_updates_all", "choose_update_provider", "review_update_list")),
    Scenario("instance_content.continue_update_errors", "Cancel or continue after partial resource identification", resource_updates.failure_recovery, manages_app=True),
    Scenario("instance_content.resource_optional_dependencies", "Select, decline and recheck optional dependencies in mod download review", resource_optional_dependencies.exercise, manages_app=True),
    Scenario("instance_content.resource_dependencies", "Review required dependencies, preserve installed archives and reject stale plans", resource_dependencies.exercise, manages_app=True),
    Scenario("instance_content.resource_version_dependency", "Persist a version-only dependency after loader substitution", resource_dependencies.resolved_version, manages_app=True),
    Scenario("instance_content.resource_missing_dependency", "Reject incomplete automatic plans and allow an explicitly manual installation", resource_dependencies.unavailable, manages_app=True),
    *grouped_checks(with_pack_metadata(resource_bulk_queue.exercise), (
        ("instance_content.resource_bulk_queue", "Review, cancel, recover and install multiple queued projects"),
        ("instance_content.resource_batch_interrupted", "Retain edited, replaced and disabled files during a queued install"),
    )),
    Scenario("instance_content.resource_install_loader_prompt", "Install a loader from a missing-loader prompt and resume mod browsing", resource_install_loader_prompt.exercise, manages_app=True),
    Scenario("instance_content.resource_project_details", "Open two Modrinth projects from their row menus and verify exact browser URLs", resource_project_details.exercise, manages_app=True),
    Scenario("instance_content.resource_pack_filters", "Browse resource packs without filters and show CurseForge availability", resource_filters.resource_pack, manages_app=True),
    Scenario("instance_content.texture_pack_filters", "Reject modern versions and recover with Reset in texture packs", resource_filters.texture_pack, manages_app=True),
    Scenario("instance_content.resource_filters", "Toggle installed and loader filters, restore Sodium results and preserve local mods", resource_filters.exercise, manages_app=True),
    Scenario("instance_content.resource_search", "Verify paginated search, loaded project artwork and cache reuse after scrolling back",
             partial(resource_search_sort.exercise, artwork=True), manages_app=True),
    Scenario("instance_content.resource_search_sort", "Compare all five Modrinth sort choices and reset pagination", resource_search_sort.exercise, manages_app=True),
    Scenario("instance_content.download_world_data_packs", "Download packs to exactly one synthetic world and reject replaced targets", download_world_data_packs.exercise, manages_app=True),
    Scenario("instance_content.download_shader_packs", "Review, install and manage a Modrinth shader pack", with_pack_metadata(download_shader_packs.exercise), manages_app=True),
    Scenario("instance_content.download_texture_packs", "Install compatible Modrinth texture packs in the legacy directory", with_pack_metadata(download_texture_packs.exercise), manages_app=True),
    *resource_versions.cases(grouped_checks),
    Scenario("instance_content.change_version_texture_packs", "Change and back up a disabled legacy texture pack", with_pack_metadata(change_version_texture_packs.exercise), manages_app=True),
    Scenario("instance_content.mod_verify_dependencies", "Verify installed selected or all mod dependencies without modifying archives", mod_verify_dependencies.exercise, manages_app=True),
    *(Scenario("instance_content.mod_dependency_" + operation, "Cancel and confirm " + operation + " with related installed mods",
               partial(mod_table.edit, operation=operation), manages_app=True)
      for operation in ("enable", "disable", "remove")),
    Scenario("instance_content.mod_padding", "Propagate all padding modes between installed Mods, downloads and Version", mod_table.padding, manages_app=True),
    Scenario("instance_content.mod_reorder", "Sort, drag and persist mod order and per-instance columns", mod_table.reorder, manages_app=True),
    *grouped_checks(mod_table.installed, (
        ("instance_content.list_mods", "Sort and select installed Mods rows and reload their order"),
        ("instance_content.filter_installed", "Filter installed mods by literal text, clear the filter and check selection"),
    )),
    *(Scenario(f"instance_content.list_{suffix}", f"Select and verify a tagged {label} after restart",
               partial(installed_pack_actions.pack, kind=kind, act="list"), manages_app=True)
      for suffix, label, kind in (("coremods", "core mod", "core_mods"), ("nilmods", "NilLoader mod", "nil_mods"))),
    Scenario("instance_content.download_mods", "Choose versions, review and verify required and optional mod downloads", mod_table.download, manages_app=True),
    Scenario("instance_content.mod_metadata_export", "Export all or selected mod metadata to clipboard or file", mod_metadata_export.exercise, manages_app=True),
    Scenario("instance_content.resource_homepage", "Reject invalid installed mod links and open exact Modrinth projects", resource_homepage.exercise, manages_app=True),
    Scenario("instance_content.resource_columns", "Persist resource columns and isolate overrides", resource_columns.exercise, manages_app=True),
    Scenario("instance_content.sort_installed", "Sort installed resources and preserve file identity on restart", sort_installed.exercise, manages_app=True),
    Scenario("instance_content.resource_details", "Inspect selected pack, mod and folder details and bounded aggregate metadata", with_pack_metadata(resource_details.exercise), manages_app=True),
    Scenario("instance_content.resource_drag_drop", "Drag a tagged archive from Finder and verify a distinct installed copy", resource_drag_drop.exercise, manages_app=True),
    Scenario("instance_content.resource_count", "Verify installed and enabled totals with filtered row membership and selection", resource_count.exercise, manages_app=True),
    Scenario("instance_content.resource_folder", "Open the resource packs folder and verify its exact Finder location", installed_pack_actions.resource_folder, manages_app=True),
    Scenario("instance_content.config_folder", "Check a missing config folder, then open the restored folder in Finder",
             partial(installed_pack_actions.resource_folder, config=True), manages_app=True),
    *(Scenario(f"instance_content.local_{act}_{suffix}", f"{act.capitalize()} tagged {label} and verify file state on restart",
               partial(installed_pack_actions.pack, kind=kind, act=act), manages_app=True)
      for kind, suffix, label in (
          ("mods", "mods", "mods"), ("core_mods", "coremods", "core mods"), ("nil_mods", "nilmods", "NilLoader mods"),
          ("data_packs", "global_data_packs", "global data packs"), ("texture_packs", "texture_packs", "texture packs"),
      ) for act in ("enable", "disable", "remove") if kind != "texture_packs" or act != "remove"),
    Scenario("instance_content.local_disable_resource_packs", "Disable the tagged resource pack and verify the installed archive", partial(installed_pack_actions.pack, kind="resource", act="disable"), manages_app=True),
    Scenario("instance_content.local_enable_resource_packs", "Enable the tagged resource pack and verify the installed archive", partial(installed_pack_actions.pack, kind="resource", act="enable"), manages_app=True),
    Scenario("instance_content.list_shader_packs", "List the tagged shader pack and verify the installed archive", partial(installed_pack_actions.pack, kind="shader", act="list"), manages_app=True),
    Scenario("instance_content.local_disable_shader_packs", "Disable the tagged shader pack and verify the installed archive", partial(installed_pack_actions.pack, kind="shader", act="disable"), manages_app=True),
    Scenario("instance_content.local_enable_shader_packs", "Enable the tagged shader pack and verify the installed archive", partial(installed_pack_actions.pack, kind="shader", act="enable"), manages_app=True),
    Scenario("instance_content.local_remove_shader_packs", "Remove the tagged shader pack and verify the installed archive", partial(installed_pack_actions.pack, kind="shader", act="remove"), manages_app=True),
    Scenario("instance_content.world_data_packs", "List the tagged world pack and verify the installed archive", partial(installed_pack_actions.pack, kind="world", act="list"), manages_app=True),
    Scenario("instance_content.world_data_pack_disable", "Disable the tagged world pack and verify the installed archive", partial(installed_pack_actions.pack, kind="world", act="disable"), manages_app=True),
    Scenario("instance_content.world_data_pack_enable", "Enable the tagged world pack and verify the installed archive", partial(installed_pack_actions.pack, kind="world", act="enable"), manages_app=True),
    Scenario("instance_content.world_data_pack_remove", "Remove the tagged world pack and verify the installed archive", partial(installed_pack_actions.pack, kind="world", act="remove"), manages_app=True),
    Scenario("instance_content.open_servers", "Verify open servers with tagged fixtures", partial(local_content_actions.server, act="open"), manages_app=True),
    Scenario("instance_content.server_add", "Verify server add with tagged fixtures", partial(local_content_actions.server, act="add"), manages_app=True),
    Scenario("instance_content.server_drag", "Drag a server across two rows in both directions and preserve nested metadata after reopening", server_refresh.reorder, manages_app=True),
    Scenario("instance_content.server_move_up", "Verify server move up with tagged fixtures", partial(local_content_actions.server, act="up"), manages_app=True),
    Scenario("instance_content.server_move_down", "Verify server move down with tagged fixtures", partial(local_content_actions.server, act="down"), manages_app=True),
    Scenario("instance_content.server_edit_name", "Verify server edit name with tagged fixtures", partial(local_content_actions.server, act="name"), manages_app=True),
    Scenario("instance_content.server_edit_address", "Verify server edit address with tagged fixtures", partial(local_content_actions.server, act="address"), manages_app=True),
    Scenario("instance_content.server_resource_policy", "Verify server resource policy with tagged fixtures", partial(local_content_actions.server, act="policy"), manages_app=True),
    Scenario("instance_content.server_remove", "Verify server remove with tagged fixtures", partial(local_content_actions.server, act="remove"), manages_app=True),
    Scenario("instance_content.open_screenshots", "Verify open screenshots with tagged fixtures", partial(local_content_actions.shot, act="gallery"), manages_app=True),
    Scenario("instance_content.screenshot_replacement", "Reject a replaced screenshot during rename and deletion",
             partial(local_content_actions.shot, act="replacement"), manages_app=True),
    Scenario("instance_content.screenshot_rename", "Verify screenshot rename with tagged fixtures", partial(local_content_actions.shot, act="rename"), manages_app=True),
    Scenario("instance_content.screenshot_remove", "Verify screenshot remove with tagged fixtures", partial(local_content_actions.shot, act="remove"), manages_app=True),
    Scenario("instance_content.screenshot_copy_image", "Verify screenshot copy image with tagged fixtures", partial(local_content_actions.shot, act="image"), manages_app=True),
    Scenario("instance_content.screenshot_copy_files", "Verify screenshot copy files with tagged fixtures", partial(local_content_actions.shot, act="files"), manages_app=True),
    Scenario("instance_content.screenshot_folder", "Verify screenshot folder with tagged fixtures", local_content_actions.screenshot_folder, manages_app=True),
    Scenario("instance_content.screenshot_open", "Verify screenshot open with tagged fixtures", partial(local_content_actions.shot, act="open"), manages_app=True),
    Scenario("instance_content.change_version_shader_packs", "Replace an identified shader and validate its backup", with_pack_metadata(download_shader_packs.change_version), manages_app=True),
    *grouped_checks(partial(local_content_actions.launch_target, world=True), (
        ("instance_content.world_play", "Reject stale selection, verify wrapper routing and enter a disposable world in vanilla Minecraft"),
        ("launching.quick_play_world", "Confirm the signed-in game joins and locks the selected disposable world"),
    ), game=True),
    *grouped_checks(partial(local_content_actions.launch_target, world=False), (
        ("instance_content.server_join", "Verify wrapper routing and a vanilla Minecraft connection to the selected loopback server"),
        ("launching.quick_play_server", "Verify the selected server destination through a loopback handshake"),
    ), game=True),
    Scenario("instance_content.world_import", "Import a selected ZIP and verify extracted world data", partial(local_content_actions.imported_file, world=True), manages_app=True),
    Scenario("instance_content.screenshot_import", "Import a selected image and verify its bytes", partial(local_content_actions.imported_file, world=False), manages_app=True),
    Scenario("instance_content.world_export", "Export a world, verify ZIP contents and reject a collision after restart", local_content_actions.export_world, manages_app=True),
    Scenario("instance_content.world_external_tool", "Run a configured marker tool in the selected world", local_content_actions.configured_tool, manages_app=True),
    Scenario("instance_content.open_worlds", "Verify open worlds with tagged fixtures", partial(local_content_actions.world, act="open"), manages_app=True),
    Scenario("instance_content.world_seed", "Verify world seed with tagged fixtures", partial(local_content_actions.world, act="seed"), manages_app=True),
    Scenario("instance_content.world_folder", "Verify world folder with tagged fixtures", partial(local_content_actions.world, act="folder"), manages_app=True),
    Scenario("instance_content.world_icon_reset", "Verify world icon reset with tagged fixtures", partial(local_content_actions.world, act="icon"), manages_app=True),
    Scenario("instance_content.world_copy", "Verify world edits, collision handling, cancellation and independent saves", world_refresh.edits, manages_app=True),
    Scenario("instance_content.world_rename", "Verify world edits, collision handling, cancellation and independent saves", world_refresh.edits, manages_app=True),
    Scenario("instance_content.world_remove", "Verify world edits, collision handling, cancellation and independent saves", world_refresh.edits, manages_app=True),
    Scenario("instance_content.world_refresh", "Refresh worlds and recover from missing or invalid saves", world_refresh.exercise, manages_app=True),
    Scenario("java.downloader_quit", "Quit during Java staging and verify runtime directories and global and instance settings after restart",
             partial(download_abort.exercise, instance=False, quit_active=True), manages_app=True),
    Scenario("java.downloader_abort", "Cancel a managed Adoptium archive from global settings", partial(download_abort.exercise, instance=False), manages_app=True),
    Scenario("java.instance_download_abort", "Cancel a Mojang manifest download for the instance", partial(download_abort.exercise, instance=True), manages_app=True),
    Scenario("java.instance_downloader", "Open the instance Java catalog, check recommendations and cancel", partial(instance_download.exercise, cancel_only=True), manages_app=True),
    Scenario("java.instance_download_select", "Install a managed Java build and apply it only to the disposable instance", instance_download.exercise, manages_app=True),
    *grouped_checks(partial(catalog_sources.global_page, scenario=partial(catalog_filter_refresh.exercise, filter_only=True)), (
        ("java.downloader_recommended", "Compare recommended Adoptium Java majors with Mojang metadata"),
        ("java.downloader_open", "Open Downloads from the global Java page"),
        ("java.downloader_mojang", "Check the initial Mojang provider against the cached major versions"),
        ("java.downloader_adoptium", "Switch to Adoptium and inspect the available majors"),
        ("java.downloader_azul", "Verify the Azul Zulu recommendations against Mojang metadata"),
        ("java.downloader_ibm", "Verify the IBM Semeru recommendations against Mojang metadata"),
        ("java.downloader_cancel", "Back out before downloading, reopen the catalog and verify the selection"),
    )),
    *grouped_checks(managed_java.install, (
        ("java.downloader_major", "Choose Mojang Java 21 and verify its selected state"),
        ("java.downloader_build", "Install a macOS runtime, run JavaCheck and verify the managed entry after restart"),
    )),
    *grouped_checks(managed_java.choose_folder, (
        ("java.managed_folder", "Verify the selected runtime root on disk and after restart"),
        ("java.managed_folder_browse", "Cancel and accept the native managed Java folder picker"),
    )),
    *grouped_checks(managed_java.installations, (
        ("java.managed_open", "Open the empty installations list in a disposable Java root"),
        ("java.managed_details", "Verify the managed version, architecture, binary and copied path"),
        ("java.managed_refresh", "Rescan an added installation and changed management marker"),
        ("java.managed_alias", "Prefer the real managed executable and keep its directory alias through cancellation and removal"),
        ("java.managed_remove", "Cancel removal, reject a replaced installation, refresh and remove only the new runtime"),
    )),
    Scenario("java.downloader_refresh", "Refresh the active Java provider and selected build metadata", partial(catalog_sources.global_page, scenario=catalog_filter_refresh.exercise), manages_app=True),
    Scenario("java.instance_detect", "Detect and cancel the scoped Java installation picker", partial(instance_detect.exercise, mode="detect"), manages_app=True, game=True),
    Scenario("java.instance_detect_select", "Select Java, check 32-bit advice and persist Java 17", instance_detect.exercise, manages_app=True, game=True),
    *grouped_checks(partial(instance_detect.exercise, mode="global"), (
        ("java.global_detect", "Scan installed Java, check runtime details and 32-bit advice, refresh and cancel"),
        ("java.global_detect_details", "Compare discovered Java versions, architecture and paths with the guest probes"),
    ), game=True),
    Scenario("java.global_detect_select", "Choose detected Java and verify selection and reset over restarts", partial(instance_detect.exercise, mode="global_select"), manages_app=True, game=True),
    *grouped_checks(global_installation.browse, (
        ("java.global_browse", "Cancel, reject a non-executable file, and save a valid Java selection"),
        ("java.global_executable", "Verify the default executable on disk, reopen and restore automatic Java"),
    ), game=True),
    *grouped_checks(global_installation.limits_and_arguments, (
        ("java.global_minimum_memory", "Check rejected and valid changes to the global minimum Java heap"),
        ("java.global_maximum_memory", "Persist the maximum Java heap after correcting an excessive limit"),
        ("java.global_memory_notice", "Verify advice for reversed and excessive global heap settings"),
        ("java.global_jvm_arguments", "Persist global JVM arguments and read them back after restart"),
        ("java.global_jvm_arguments_check", "Reject unsupported memory and version flags without losing saved JVM arguments"),
    )),
    Scenario("java.test_quit", "Quit while testing Java and check the process and saved settings after restart",
             global_installation.quit_while_testing, manages_app=True),
    Scenario("java.global_test", "Test Java with fixed heap settings and JVM arguments, then report an empty path", global_installation.test_settings, manages_app=True, game=True),
    Scenario("java.auto_detect", "Reselect a compatible pin without writing an instance override",
             automatic.auto_detect, manages_app=True, game=True),
    Scenario("java.minecraft_runtime", "Detect and automatically use a nested Minecraft runtime without a pin",
             automatic.minecraft_runtime, manages_app=True, game=True),
    Scenario("java.auto_download_failure", "Distinguish a failed first Java download from an update with a usable managed runtime",
             automatic_failures.exercise, manages_app=True, game=True),
    Scenario("java.auto_download", "Check the recommended Mojang runtime and reuse it after restart",
             automatic.auto_download, manages_app=True, game=True),
    Scenario("java.auto_update", "Update only an eligible, automatically managed Mojang installation",
             automatic.auto_update, manages_app=True, game=True),
    Scenario("java.launch_auto_pin_priority", "Prefer the saved Java pin even when automatic downloads are enabled",
             automatic.pin_priority, manages_app=True, game=True),
    Scenario("java.global_memory_low_warning", "Check safe defaults, continuation and suppressed warnings under simulated pressure",
             partial(pressure.exercise, instance=False), manages_app=True, game=True),
    Scenario("java.instance_memory_low_warning", "Check instance pressure overrides, explicit cancellation and Escape",
             partial(pressure.exercise, instance=True), manages_app=True, game=True),
    Scenario("java.launch_auto_missing", "Report failed automatic detection and an empty fallback before pre-launch",
             automatic.auto_missing, manages_app=True, game=True),
    *grouped_checks(automatic.compatibility, (
        ("java.launch_compatibility", "Block an incompatible Java major unless the explicit override is set"),
        ("java.launch_memory_limit_32_bit", "Log the 32-bit heap warning only above 2048 MiB and retain launch behavior"),
    ), game=True),
    Scenario("java.auto_dependencies", "Check Java automatic setting prerequisites and stored toggle values", global_installation.dependencies, manages_app=True),
    Scenario("java.global_compatibility_skip", "Toggle and verify the saved Java compatibility-check preference", partial(global_installation.setting_toggle, key="IgnoreJavaCompatibility"), manages_app=True),
    Scenario("java.startup_skip_wizard", "Verify the persisted startup prompt preference", partial(global_installation.setting_toggle, key="IgnoreJavaWizard"), manages_app=True),
    *(Scenario(f"java.{case.__name__}", title, case, manages_app=True, game=True)
      for case, title in (
          (instance_preferences.instance_settings, "Open Java settings and check independent inherited controls"),
          (instance_preferences.instance_installation_override, "Enable a local Java installation and restore inheritance"),
          (instance_preferences.instance_executable, "Reject a missing executable and save the corrected Java path"),
          (instance_preferences.instance_browse, "Cancel native browsing, then choose Java and verify the saved file"),
          (instance_preferences.instance_compatibility_skip, "Persist the local compatibility setting and restore inheritance"),
          (instance_preferences.instance_test, "Test the effective Java arguments and recover after a failed probe"),
          (instance_preferences.instance_memory_override, "Change memory inheritance independently of JVM arguments"),
          (instance_preferences.instance_minimum_memory, "Reject too little memory and persist the corrected minimum"),
          (instance_preferences.instance_maximum_memory, "Reject an oversized allocation and persist the corrected maximum"),
          (instance_preferences.instance_arguments_override, "Copy, save and clear a local JVM arguments override"),
          (instance_preferences.instance_jvm_arguments, "Normalize line breaks and preserve quoted JVM arguments"),
          (instance_preferences.instance_jvm_argument_check, "Reject conflicting JVM arguments and persist the correction"),
          (instance_preferences.persisted_jvm_arguments, "Reject saved inherited and overridden JVM arguments before launching"),
      )),
    *grouped_checks(instance_memory_notice.exercise, (
        ("java.instance_memory_reversed", "Edit only the maximum in an existing reversed pair and reopen Java settings"),
        ("java.instance_memory_notice", "Check live memory advice, invalid input, automatic saving, sorted limits and inheritance"),
    )),
    Scenario("java.instance_providers", "Compare instance compatibility filters across all four providers", partial(catalog_sources.instance_sources, case="providers"), manages_app=True),
    Scenario("java.instance_empty_recommendations", "Show every provider major without a Minecraft version", partial(catalog_sources.instance_sources, case="empty"), manages_app=True),
    Scenario("java.instance_missing_recommendations", "Recover from missing Minecraft metadata by clearing Recommended", partial(catalog_sources.instance_sources, case="missing"), manages_app=True),
    Scenario("java.pin_majors", "Merge pin rows, refresh and cancel an empty Detect result, and restart", catalog_sources.pin_majors, manages_app=True),
    Scenario("java.pin_browse", "Cancel, reject a non-executable file, and persist a Java pin from Browse", pins.browse, manages_app=True, game=True),
    Scenario("java.pin_detect", "Filter detected Java by major and save the selected pin automatically", partial(instance_detect.exercise, mode="pin"), manages_app=True, game=True),
    Scenario("java.pin_edit", "Resolve absolute, PATH and relative pins and cancel a draft", partial(pins.exercise, mode="edit"), manages_app=True),
    Scenario("java.pin_clear", "Clear a saved Java pin and restart", partial(pins.exercise, mode="clear"), manages_app=True),
    Scenario("java.pin_missing_warning", "Warn but save missing, non-executable and data-only bare pins", partial(pins.exercise, mode="missing"), manages_app=True),
    Scenario("java.downloader_failure", "Hold and fail metadata refresh and switch providers", catalog_sources.provider_failure, manages_app=True),
    Scenario("java.settings", "Find Java installation and executable controls", partial(catalog_sources.global_page, scenario=java.installation), manages_app=True),
    *(Scenario("instance_settings.quick_play_" + mode, "Exercise Quick Play " + mode + " in a tagged 1.20.1 world", quick_play.combined, manages_app=True, game=True)
      for mode in ("enable", "destination", "server", "world", "world_selection")),
    Scenario("instance_settings.hide_launcher", "Check legacy overrides, manual and automatic restoration on a split workspace", hide_launcher.exercise, manages_app=True, game=True),
    Scenario("launching.close_after_launch", "Check presentation and restoration on a real Minecraft client", hide_launcher.exercise, manages_app=True, game=True),
    Scenario("launcher_settings.minecraft_hide_launcher", "Check inherited launcher visibility and restore the original preference", hide_launcher.inherited, manages_app=True, game=True),
    Scenario("instance_settings.maximized", "Verify maximized settings and a real launch", window_maximized.combined, manages_app=True, game=True),
    Scenario("instance_settings.maximized_warning", "Verify modern and synthetic legacy compatibility warnings", window_maximized.combined, manages_app=True, game=True),
    Scenario("instance_settings.window_width", "Check both saved and live dimensions in one embedded launch", window_size.both_dimensions, manages_app=True, game=True),
    Scenario("instance_settings.window_height", "Check both saved and live dimensions in one embedded launch", window_size.both_dimensions, manages_app=True, game=True),
    *(Scenario("instance_settings.window_" + mode, "Verify embedded window geometry for " + mode,
               partial(window_layout_guards.exercise, mode=mode), manages_app=True, game=True)
      for mode in ("clamp", "multiple_tabs", "fullscreen")),
    Scenario("instance_settings.window_concurrent", "Keep the first client intact during a second launch", window_concurrent.exercise, manages_app=True, game=True),
    Scenario("instance_settings.apply", "Persist a command on quit and reject edits for a replaced instance", command_variables.save_on_quit, manages_app=True),
    Scenario("instance_settings.pre_load", "Verify saved pre-load variables and stop before later launch phases on failure",
             command_variables.pre_load, manages_app=True, game=True),
    Scenario("instance_settings.pre_load_reload", "Reload command changes made during signed-in launch", command_variables.pre_load_reload, manages_app=True, game=True),
    Scenario("instance_settings.wrapper_missing", "Report an unavailable wrapper at Fatal severity before game startup", command_variables.wrapper_missing, manages_app=True, game=True),
    Scenario("instance_settings.command_variables", "Read all six static command variables with and without overrides", command_variables.exercise, manages_app=True),
    Scenario("instance_settings.local_settings_draft", "Verify local settings actions and retain a Java draft across tabs",
             instance_help.exercise, manages_app=True),
    Scenario("instance_settings.open_global_minecraft", "Open global Minecraft settings and retarget to Java with an unsaved draft", partial(open_global.exercise, page="Minecraft"), manages_app=True),
    Scenario("instance_settings.open_global_java", "Open global Java settings and retarget to Minecraft with an unsaved draft", partial(open_global.exercise, page="Java"), manages_app=True),
    Scenario("instance_settings.legacy_override", "Verify the effective legacy online fixes flag in synthetic launch arguments",
             runtime_arguments.legacy, manages_app=True, game=True),
    Scenario("instance_settings.native_sdl_load", "Pass the custom SDL path to a Java fixture and verify the exact library is mapped",
             runtime_arguments.load_sdl, manages_app=True, game=True),
    Scenario("instance_settings.native_override_load", "Verify custom GLFW and OpenAL load in the disposable Minecraft JVM",
             real_game.native_libraries, manages_app=True, game=True),
    Scenario("instance_settings.native_override", "Verify effective native paths and custom environment passed to an instance wrapper",
             runtime_arguments.native_and_environment, manages_app=True, game=True),
    Scenario("instance_settings.environment_add", "Add, edit and remove an instance variable and verify automatic saving and restart",
             runtime_parity.instance_environment, manages_app=True),
    Scenario("instance_settings.environment_clear", "Clear all synthetic variables, revert and save an empty override", environment_clear.exercise, manages_app=True),
    Scenario("instance_settings.settings", "Open per-instance game window overrides", instance_settings.minecraft, manages_app=True),
    *minecraft_preferences.cases(grouped_checks),
    Scenario("mod_loaders.download_all", "Download game files from Version without launching Minecraft", download_all.download_all, manages_app=True),
    Scenario("mod_loaders.open_minecraft_folder", "Open the created and existing Minecraft directories in Finder", version_folders.open_minecraft_folder, manages_app=True),
    Scenario("mod_loaders.open_libraries_folder", "Open instance-local libraries in Finder and reject a linked folder", version_folders.open_libraries_folder, manages_app=True),
    Scenario("mod_loaders.component_warnings", "Inspect selected component warning and error details", component_warnings.component_warnings, manages_app=True),
    Scenario("mod_loaders.move_component_down", "Reorder a component with Option+Down and Option+Up and verify the saved order", version_controls.move_component_down, manages_app=True),
    Scenario("mod_loaders.list_components", "Check component names, identifiers, versions, state and protected actions",
             component_actions.list_components, manages_app=True),
    Scenario("mod_loaders.open_loader_picker", "Open the existing instance loader catalog and return without installation",
             component_actions.open_loader_picker, manages_app=True),
    Scenario("mod_loaders.choose_loader_version", "Filter and select a compatible Fabric version, then cancel",
             component_actions.choose_loader_version, manages_app=True),
    Scenario("mod_loaders.refresh_loader_catalog", "Refresh the Fabric catalog and preserve its filter and selection",
             partial(component_actions.choose_loader_version, refresh=True), manages_app=True),
    Scenario("mod_loaders.install_forge", "Install Forge on Minecraft 1.20.1 and verify the saved release",
             partial(version_controls.install_loader, uid="net.minecraftforge", minecraft="1.20.1"), manages_app=True),
    Scenario("mod_loaders.change_minecraft", "Cancel and apply Minecraft version changes and verify the saved Java settings",
             component_actions.change_minecraft, manages_app=True),
    Scenario("mod_loaders.dependency_recovery", "Keep a manual runtime after a rejected version change, then repair and retry",
             component_actions.dependency_recovery, manages_app=True),
    Scenario("mod_loaders.saved_duplicates", "Honor the first saved component while validating later occurrences",
             component_actions.saved_duplicates, manages_app=True),
    Scenario("mod_loaders.change_with_disabled_loader", "Keep disabled Forge compatible when changing Minecraft",
             component_actions.change_with_disabled_loader, manages_app=True),
    Scenario("mod_loaders.enable_component", "Enable a component without changing the selected sibling and restart",
             partial(component_actions.toggle, enable=True), manages_app=True),
    Scenario("mod_loaders.disable_component", "Disable a component without changing the selected sibling and restart",
             partial(component_actions.toggle, enable=False), manages_app=True),
    Scenario("mod_loaders.remove_component", "Cancel, reject external override replacements and remove a freshly reviewed component",
             component_actions.remove_component, manages_app=True),
    Scenario("mod_loaders.move_component_up", "Move a local component up and check the saved order after restart",
             component_actions.move_component_up, manages_app=True),
    Scenario("mod_loaders.customize_component", "Copy a cached component to a local override and restart",
             local_components.customize_component, manages_app=True),
    Scenario("mod_loaders.edit_component", "Open the exact local patch in a tagged editor and preserve its contents",
             local_components.edit_component, manages_app=True),
    Scenario("mod_loaders.revert_component", "Cancel, reject external replacement and revert a newly reviewed override",
             local_components.revert_component, manages_app=True),
    Scenario("mod_loaders.import_component", "Cancel, reject invalid JSON and import a local component without changing its bytes",
             local_components.import_component, manages_app=True),
    Scenario("mod_loaders.add_empty_component", "Cancel and validate local component creation, then verify the stored patch",
             local_components.add_empty_component, manages_app=True),
    Scenario("mod_loaders.add_jar_mod", "Add a synthetic JAR mod and verify the local payload and patch",
             local_components.add_jar_mod, manages_app=True),
    Scenario("mod_loaders.replace_minecraft_jar", "Replace the Minecraft client with an inert archive and refuse a duplicate",
             local_components.replace_minecraft_jar, manages_app=True),
    Scenario("mod_loaders.add_java_agent", "Reject a missing Premain-Class and add an inert local agent",
             local_components.add_java_agent, manages_app=True),
    Scenario("mod_loaders.reinstall_disabled_loader", "Reinstall a disabled loader at the same version and verify that it is enabled", version_controls.reinstall_disabled_loader, manages_app=True),
    Scenario("mod_loaders.install_fabric", "Check Fabric and Quilt version limits, cancel, then install Fabric and verify selection and persistence",
             partial(version_controls.install_loader, uid="net.fabricmc.fabric-loader", minecraft="1.20.1"), manages_app=True),
    Scenario("mod_loaders.install_quilt", "Install Quilt from Version and verify both selection and persistence",
             partial(version_controls.install_loader, uid="org.quiltmc.quilt-loader", minecraft="1.20.1"), manages_app=True),
    Scenario("mod_loaders.install_neoforge", "Install NeoForge from Version and verify both selection and persistence",
             partial(version_controls.install_loader, uid="net.neoforged", minecraft="1.21.1"), manages_app=True),
    Scenario("mod_loaders.install_liteloader", "Install LiteLoader from Version and verify both selection and persistence",
             partial(version_controls.install_loader, uid="com.mumfrey.liteloader", minecraft="1.12.2"), manages_app=True),
    Scenario("mod_loaders.change_loader_version", "Change the installed Fabric release and verify selection and persistence",
             partial(version_controls.install_loader, uid="net.fabricmc.fabric-loader", minecraft="1.20.1", change_version=True), manages_app=True),
    Scenario("mod_loaders.reload_components", "Reload the installed profile and recover from a malformed file", reload_components.reload_components, manages_app=True),
    Scenario("mod_loaders.open_version_page", "Reopen Version after an external edit and recover from malformed JSON",
             version_open.exercise, manages_app=True),
    Scenario("mod_loaders.conflicting_loaders", "Cancel, keep, disable or uninstall conflicting stock loaders", conflicting_loaders.conflicting_loaders, manages_app=True),
    *grouped_checks(loader_launch.exercise, (
        ("mod_loaders.keep_conflict_launch", "Check the one-way warning and both enabled loaders at Java handoff after Keep"),
        ("launching.latest_loader", "Refresh a stale linked loader when Use Latest advances Minecraft, then restart"),
    ), game=True),
    Scenario("launching.catalog_recovery", "Repair a damaged Minecraft index on launch without changing the pinned release",
             partial(loader_launch.exercise, case="repair"), manages_app=True, game=True),
    Scenario("launching.latest_loader_unavailable", "Keep the original profile when the latest game has no compatible loader",
             partial(loader_launch.exercise, case="unavailable"), manages_app=True, game=True),
    Scenario("launching.latest_loader_replaced", "Keep an identical external profile replacement during a held loader update",
             partial(loader_launch.exercise, case="replaced"), manages_app=True, game=True),
    Scenario("launching.latest_loader_override", "Keep a new Minecraft override while a loader update is pending",
             partial(loader_launch.exercise, case="override"), manages_app=True, game=True),
    Scenario("launching.latest_loader_cancel", "Cancel a held loader upgrade and preserve the cache and profile after restart",
             partial(loader_launch.exercise, case="cancel"), manages_app=True, game=True),
    Scenario("mod_loaders.recommend_lwjgl", "Check Minecraft-specific LWJGL recommendations and cancel", recommend_lwjgl.recommend_lwjgl, manages_app=True),
    Scenario("mod_loaders.change_mappings_version", "Choose Fabric and Quilt mappings and verify reload and restart", mappings.exercise, manages_app=True),
    Scenario("mod_loaders.change_component_version", "Keep the installed catalog choice across a filter, reload and restart",
             partial(mappings.exercise, packages=("qa.component",)), manages_app=True),
    Scenario("mod_loaders.filter_components", "Filter installed version components and restore the full profile", mod_loaders.filter_components, manages_app=True),
    Scenario("mod_loaders.refresh_minecraft_catalog", "Refresh Minecraft versions in both creation entry points", refresh_minecraft_catalog.refresh_minecraft_catalog, manages_app=True),
    Scenario("mod_loaders.picker", "Find Fabric, Forge and Quilt in the loader picker", mod_loaders.picker, manages_app=True),
    Scenario("modpacks.modrinth", "Install COBBLEVERSE 1.8.1 and verify managed IDs, components, bundled mod and indexed downloads after restart", live_archives.cobbleverse, manages_app=True),
    Scenario("modpacks.modrinth_trust_prompt", "Decline and approve bundled and external fallback files, then verify the reviewed bytes after restart", platform_archives.bundled, manages_app=True),
    Scenario("modpacks.modrinth_optional_mods", "Cancel or confirm Modrinth selections, approve a bundled file and verify enabled and disabled downloads", platform_archives.optional, manages_app=True),
    *grouped_checks(atl_options.exercise, (
        ("modpacks.atlauncher_optional_mods", "Exercise recommendations, exclusive groups and warnings, then verify the installed files"),
        ("modpacks.atlauncher_share_code", "Check share-code errors, cancellation and successful replacement of optional selections"),
        ("modpacks.atlauncher_install", "Check the committed ATLauncher pack, components and selected file digests after restart"),
    ), single_pane=True),
    Scenario("modpacks.atlauncher_dependencies", "Select a mod and its dependency, disable the dependency and verify cancellation leaves the library unchanged", atl_options.dependencies, manages_app=True),
    Scenario("modpacks.managed_modrinth_mismatch", "Cancel a mismatched local pack, then import separately and verify both instances after restart",
             managed_review.mismatch, manages_app=True),
    Scenario("modpacks.managed_modrinth_file", "Cancel and approve a local managed update with a bundled file and verify preserved saves", partial(mod_behavior.update_prompt, skip=False), manages_app=True),
    Scenario("modpacks.atlauncher_extraction_order", "Install an optional mod over extracted files independently of manifest order",
             atl_options.extracted_mods, manages_app=True),
    Scenario("modpacks.managed_quit", "Quit with a pack replacement staged for review and verify the original tree and saves after restart",
             partial(managed_review.override_conflicts, quit_at_review=True), manages_app=True),
    Scenario("modpacks.managed_override_conflicts", "Review local edits and deletions, cancel or apply mixed choices, and verify effective override hashes across updates and restart", managed_review.override_conflicts, manages_app=True),
    Scenario("modpacks.managed_indexed_overrides", "Keep, restore or replace local edits when an override becomes an indexed download",
             managed_review.indexed_overrides, manages_app=True),
    Scenario("modpacks.managed_indexed_transitions", "Preserve downloaded files and activate required mods when optional flags change",
             managed_review.indexed_transitions, manages_app=True),
    Scenario("modpacks.managed_modrinth_url", "Apply a direct Modrinth release URL and preserve a locally edited file removed by the pack", managed_review.direct_url, manages_app=True),
    *grouped_checks(managed_review.catalog_links, (
        ("modpacks.managed_pack_details", "Inspect the installed project, release and provider, then open the exact Modrinth project"),
        ("modpacks.managed_version_suggestion", "Compare the initial release selection with the newest available public version"),
        ("modpacks.managed_pack_changelog", "Open the selected release page and keep the installed version and world intact"),
    )),
    *grouped_checks(partial(managed_review.direct_url, catalog=True), (
        ("modpacks.managed_modrinth_version", "Cancel and apply a catalog release, then check the local edit, save and release after restart"),
        ("modpacks.managed_pack_reload", "Reopen the updated pack, reload the catalog and verify the installed version is disabled"),
        ("modpacks.managed_update_confirmation", "Cancel an explicit replacement without writes, then confirm and review local changes"),
    )),
    Scenario("modpacks.local_curseforge_import", "Reject an invalid manifest, import only local overrides and inspect saved references and remote denials", platform_archives.offline, manages_app=True),
    *(Scenario("modpacks.export_" + case, description, partial(platform_archives.platform,mode=mode), manages_app=True)
      for case,mode,description in (
          ("modrinth","modrinth","Inspect the Modrinth summary, name, version and bundled overrides"),
          ("curseforge","curseforge","Explicitly include saved file IDs with the local override ZIP"),
          ("pack_metadata","metadata","Set name, author and version, verify metadata and no external IDs by default"),
          ("pack_overrides","overrides","Select a single override and inspect the resulting .mrpack"),
          ("instance_files","instance","Expand and reset individual selection, reject stale files and inspect the ZIP"))),
    Scenario("modpacks.archive_drag_drop", "Drop native files and HTTPS URLs, cancel drafts and verify both local formats after restart", external_packs.archives, manages_app=True),
    Scenario("modpacks.archive_drop_batch", "Ignore plain text and review a broken archive, ZIP and mrpack in order, verifying both imports after restart", external_packs.batch, manages_app=True),
    Scenario("modpacks.remote_modrinth_project", "Drop a Modrinth project link, check exact selection and cancel without installing", external_packs.project, manages_app=True),
    Scenario("workspace.link_modrinth", "Open a cold and running Sheep via LaunchServices and check invalid links", external_packs.links, manages_app=True),
    Scenario("modpacks.remote_import", "Cancel idle and downloading URLs, reject invalid and missing archives, import and verify a public pack", platform_archives.direct, manages_app=True),
    Scenario("modpacks.duplicate_import_quit", "Quit at a duplicate pack prompt and keep the original instance intact",
             import_page.quit_during_duplicate, manages_app=True),
    Scenario("modpacks.import_quit", "Quit during local extraction, then check staging, inputs and library after restart",
             import_page.quit_during_extraction, manages_app=True),
    Scenario("modpacks.import_page", "Browse or enter archives in Create Instance, retry errors, cancel downloads, and verify imports after restart", import_page.exercise, manages_app=True),
    Scenario("modpacks.local_technic_import", "Reject a malformed Technic JAR, then import a native Technic pack and verify its loader and files",
             import_page.exercise_technic, manages_app=True),
    Scenario("modpacks.technic_install_zip", "Select a single-ZIP Technic release and verify its complete mod and loader inventory after restart",
             live_archives.technic_zip, manages_app=True),
    REAL_ARCHIVES,
    *ARCHIVE_CLIENTS,
    Scenario("modpacks.ftb_app_import", "Discover local FTB App instances, browse and filter, reject unsafe sources and verify copied files after restart", ftb_app_import.exercise, manages_app=True),
    *(case for provider, extra in (
        ("modrinth", ()),
        ("atlauncher", ()),
        ("ftb", (
            ("modpacks.ftb_install", "Install a current FTB pack and verify managed metadata and game files"),
            ("modpacks.ftb_empty_file", "Keep the declared empty FTB file through installation, ZIP export and restarted import"),
        )),
        ("technic", (("modpacks.technic_install_solder", "Verify the recommended Solder build, its modpack file and installed contents"),)),
    ) for case in grouped_checks(partial(live_archives.exercise, provider=provider), (
        (f"modpacks.{provider}_archive_roundtrip", f"Install a real {provider} pack, export ZIP and compare every game file by SHA-256 after restart"),
        *extra,
    ), single_pane=True)),
    Scenario("modpacks.export_quit", "Quit before publishing an exported ZIP, then verify staging cleanup and original files",
             archives.export_quit, manages_app=True),
    Scenario("modpacks.export_instance_zip", "Cancel, export default contents, inspect the ZIP and reimport it", partial(archives.export, selection=False), manages_app=True),
    *grouped_checks(partial(archives.export, selection=True), (
        ("modpacks.export_instance_selection", "Select files in the tree and verify pack data, bin restrictions, options and saves"),
        ("modpacks.export_debug_profile", "Opt into debug display settings while excluding unrelated JSON files and backups"),
    ), single_pane=True),
    Scenario("modpacks.mixed_zip_import", "Import mixed BZip2, LZMA, stored and Deflate ZIP entries and reopen the instance", archives.mixed_zip_import, manages_app=True),
    Scenario("modpacks.local_instance_zip_import", "Cancel, reject invalid files, import wrapped instance and verify fresh identity", partial(archives.local_import, mrpack=False), manages_app=True),
    Scenario("modpacks.local_mrpack_import", "Import a local Modrinth archive and verify index and overrides after restart", partial(archives.local_import, mrpack=True), manages_app=True),
    Scenario("modpacks.open_modrinth_catalog", "Open the Modrinth catalog and find search controls", modpacks.modrinth, manages_app=True),
    *(Scenario(f"modpacks.open_{provider}_catalog", f"Open the {label} catalog and return with Forward",
               partial(catalog_browsing.open_catalog, provider=provider), manages_app=True)
      for provider, label in catalog_browsing.LABEL.items() if provider != "modrinth"),
    *(Scenario(f"modpacks.{provider}_{suffix}", f"{label} · {description}",
               partial(exercise, provider=provider), manages_app=True)
      for provider, label in catalog_browsing.LABEL.items()
      for suffix, description, exercise in (
          ("search", "Search by name, replace a query and restore the catalog", catalog_browsing.search),
          ("sort", "Change sort order and preserve the query", catalog_browsing.sort),
          ("details", "Read project details and return to the search", catalog_browsing.details),
          ("versions", "Switch versions, save the draft and cancel creation", catalog_browsing.versions),
      ) if suffix != "sort" or provider in catalog_browsing.SORTS),
    Scenario("modpacks.disclosure_filter", "Persist Modrinth exclusions across catalog and editor restarts",
             catalog_browsing.disclosure_filter, manages_app=True),
    Scenario("modpacks.modrinth_filter", "Apply and reset category, loader and game filters", catalog_browsing.modrinth_filter, manages_app=True),
    Scenario("modpacks.catalog_pages", "Scroll beyond the first page of Modrinth results and return", catalog_browsing.catalog_pages, manages_app=True),
    Scenario("modpacks.project_id_search", "Find public Modrinth projects by ID and slug and recover from invalid input", catalog_browsing.project_id_search, manages_app=True),
    Scenario("modpacks.curseforge_notice", "Sheep only, check the unavailable notice", modpacks.curseforge_notice, manages_app=True),
    Scenario("workspace.bundled_tab_icons", "Check instance artwork selection without a separate tab picker or local tab packs", bundled_tabs.exercise, manages_app=True),
    *grouped_checks(workspace.sidebar_details, (
        ("instance_management.details", "Check four folder glyph colors, six management icons, cancellation and restart"),
        ("workspace.instance_sidebar_customization", "Group and move picker components, reorder actions and restore the saved layout"),
    )),
    Scenario("workspace.application_icon", "Check Sheep icons, guest bundle, AppKit rendering and absence of backend status and retired controls", application_icon.exercise, manages_app=True),
    Scenario("workspace.library_icon", "Check library and General artwork in light and dark appearances", workspace.library_icon, manages_app=True),
    Scenario("workspace.clear_metadata", "Reject a malformed index, retry after repair, preserve other caches and reject a linked root", clear_metadata.exercise, manages_app=True),
    Scenario("workspace.library_background_menu", "Open the pane menu, cancel instance creation and persist only a confirmed empty group", library_actions.exercise, manages_app=True),
    Scenario("launcher_settings.custom_background", "Import, filter and replace a GIF, pause playback and verify saved settings", custom_background.exercise, manages_app=True),
    Scenario("launcher_settings.background_shader_playback", "Edit gradient colors, verify motion, pause, restart and reset", custom_background.shader_playback, manages_app=True),
    Scenario("launcher_settings.background_image_dithering", "Verify Size limits, typed edits and clamping after restart", custom_background.image_dithering, manages_app=True),
    Scenario("launcher_settings.inactive_pane_opacity", "Verify independent resets for inactive pane opacity", interface.inactive_opacity, manages_app=True),
    Scenario("launcher_settings.pane_active_edges", "Verify active pane highlight settings across restart", interface.active_edges, manages_app=True),
    Scenario("launcher_settings.toolbar_layout", "Switch all toolbar layouts, reopen collapsed rails and retain the layout",
             interface.toolbar_layout, manages_app=True),
    Scenario("launcher_settings.toolbar_behavior", "Check Hidden keyboard overlays, inert edges and stable game and Library placement",
             interface.toolbar_behavior, manages_app=True, game=True),
    Scenario("launcher_settings.toolbar_menu", "Customize toolbar and pane controls from the GPUI toolbar menu", interface.toolbar_menu, manages_app=True),
    Scenario("launcher_settings.interface_persistence", "Verify pane, toolbar, animation and header choices across restart", interface.settings, manages_app=True),
    Scenario("launcher_settings.icon_persistence", "Verify all icon count and color choices with restart and keyboard adjustment", interface.icon_settings, manages_app=True),
    Scenario("launcher_settings.compact_split", "Verify split pane AX controls and keyboard resizing in Compact", interface.compact_split, manages_app=True),
    Scenario("workspace.launcher_log", "Filter and view launcher logs, follow updates, cancel upload and trash a synthetic archive", launcher_logs.exercise, manages_app=True),
    Scenario("workspace.launcher_log_severity", "Check warning and error colors on emitted launcher lines before and after rotation",
             log_controls.launcher_log_severity, manages_app=True),
    Scenario("workspace.launcher_log_upload", "Confirm a synthetic launcher archive against a loopback-only paste service", launcher_logs.upload, manages_app=True),
    Scenario("workspace.launcher_logs_folder", "Open the launcher log directory from Launcher Settings in Finder", launcher_logs.folder, manages_app=True),
    Scenario("workspace.window_geometry", "Restore the moved and resized launcher across close and quit with workspace restoration off",
             pane_regression.window_geometry, manages_app=True),
    Scenario("workspace.custom_title_drag", "Move custom title regions without dragging history or action buttons",
             custom_title.exercise, manages_app=True),
    Scenario("workspace.window_drag", "Move the launcher from the top edge, sidebar toolbar and both top pane headers, and reject a lower header",
             pane_regression.window_drag, manages_app=True),
    Scenario("workspace.pane_float", "Float, drag, constrain and dock a Library pane, alone and in a split",
             pane_regression.floating, manages_app=True),
    Scenario("workspace.tab_preview", "Verify the shared halfway ghost and preview threshold in all toolbar layouts and preserve the split on return",
             pane_drag.tab_preview, manages_app=True),
    Scenario("workspace.reorder_tab", "Reorder the second tab in each toolbar layout without expanding its preview",
             pane_drag.reorder_tabs, manages_app=True),
    Scenario("workspace.pane_title_drag", "Drag titles to four pane edges and a nested tab, and cancel a drag",
             pane_drag.title_drag, manages_app=True),
    Scenario("workspace.pane_header_width", "Check whole header controls, title thresholds and across-divider targeting in both pane styles",
             pane_regression.header_width, manages_app=True),
    Scenario("workspace.pane_layout_recovery", "Resize nested splits, zoom and restore, and verify proportions after changing style and window size",
             pane_regression.layout_recovery, manages_app=True),
    Scenario("workspace.focus_tab_bar", "Use the global tab-bar shortcut and navigate without a focus border",
             pane_regression.focus_tab_bar, manages_app=True),
    *grouped_checks(pane_regression.pane_commands, (
        ("workspace.split_left", "Split the focused Library to the left"),
        ("workspace.split_right", "Split the focused Library to the right"),
        ("workspace.split_up", "Split above the focused Library"),
        ("workspace.split_down", "Split below the focused Library"),
        ("workspace.split_auto", "Split along the larger dimension"),
        ("workspace.focus_pane_click", "Focus the clicked pane"),
        ("workspace.focus_pane_direction", "Focus the adjacent pane"),
        ("workspace.next_pane", "Cycle focus forward"),
        ("workspace.previous_pane", "Cycle focus backward"),
        ("workspace.back", "Return to the previous focus"),
        ("workspace.forward", "Advance through focus history"),
        ("workspace.move_pane", "Exchange the focused pane with its neighbor"),
        ("workspace.move_pane_to_tab", "Move the focused pane to a new tab"),
        ("workspace.resize_pane_keyboard", "Resize via directional commands"),
        ("workspace.balance_panes", "Restore equal pane sizes"),
        ("workspace.close_pane", "Close the focused pane and protect the last Library"),
        ("workspace.close_other_panes", "Keep only the selected pane"),
        ("workspace.close_tab", "Close a tab and preserve the last Library tab"),
    )),
    *grouped_checks(pane_regression.layout_recovery, (
        ("workspace.resize_pane_drag", "Resize the nested panes by dragging their dividers"),
        ("workspace.zoom_pane", "Zoom and restore the focused pane"),
    )),
    *grouped_checks(pane_regression.surface_games, (
        ("workspace.pane_surface_games", "Check that both game titles and images remain visible at zero surface opacity"),
        ("workspace.game_pane", "Click each embedded game and verify focus reaches the corresponding native client"),
        ("workspace.concurrent_game_panes", "Verify two running games occupy separate visible panes at the same time"),
    ), game=True),
    Scenario("workspace.pane_overlay_games", "Reveal a shared hover header above two signed-in games and check focus, click routing and surface recovery",
             pane_regression.overlay_games, manages_app=True, game=True),
    Scenario("workspace.first_run_appearance", "Choose appearance in onboarding, go back, finish and restart, then reopen and skip",
             workspace.first_run_appearance, manages_app=True),
    Scenario("workspace.new_tab", "Sheep only, open and close a second library tab", workspace.new_tab),
    Scenario("instance_management.group_remove_icon", "Hide group icon removal and retain saved built-in artwork across restart", group_icon.remove, manages_app=True),
    Scenario("instance_management.group_change_icon", "Hide group icon customization and retain saved custom artwork across restart", group_icon.exercise, manages_app=True),
    Scenario("instance_management.refresh_secondary_root", "Rediscover a restored secondary folder without switching tabs", creation_root.refresh_secondary, manages_app=True),
    Scenario("instance_management.duplicate_root_ids", "Protect instance identity and linked copies across repeated root IDs", creation_root.duplicate_ids, manages_app=True),
    Scenario("instance_management.creation_root", "Choose a configured instance folder and verify fallback and persistence", creation_root.exercise, manages_app=True),
    Scenario("instance_management.create_template", "Check creation with and without an instance template", create_template.exercise, manages_app=True),
    Scenario("instance_management.creation_icon", "Choose and cancel creation icons, reject stale custom artwork and verify persisted choices", creation_icon.exercise, manages_app=True),
    Scenario("instance_management.custom_icon", "Cancel selection, import a PNG, reject duplicate and persist use", partial(custom_icon.exercise, remove=False), manages_app=True),
    Scenario("instance_management.replace_custom_icon", "Refuse stale Replace and Delete, then replace the current icon and verify it after restart", partial(custom_icon.exercise, replace=True), manages_app=True),
    Scenario("instance_management.remove_custom_icon", "Trash an installed custom icon and preserve the original", partial(custom_icon.exercise, remove=True), manages_app=True),
    Scenario("instance_management.delete_fallback", "Require distinct confirmation after failed Trash and recheck tagged identity", delete_fallback.exercise, manages_app=True),
    Scenario("instance_management.undo_trash", "Undo Trash and verify group, shortcut, save and instance after restart", undo_trash.exercise, manages_app=True),
    Scenario("instance_management.keyboard_navigation", "Navigate library rows and groups, then restart", keyboard_navigation.exercise, manages_app=True),
    Scenario("instance_management.keyboard_context", "Open and dismiss the menu of the keyboard-focused card", keyboard_navigation.context, manages_app=True),
    Scenario("workspace.session_restore", "Reopen two named tabs and a focused split, then disable and re-enable restoration",
             session_restore.exercise, manages_app=True),
    Scenario("instance_management.restore_selection", "Restore the surviving pane and its instance by ID, and clear a missing selection", restore_selection.exercise, manages_app=True),
    Scenario("instance_management.copy", "Copy files with independent metadata, playtime and saves", partial(copy.exercise, mode="files"), manages_app=True),
    Scenario("instance_management.copy_guards", "Reject invalid or replaced copy sources, cancel changes and verify after restart", copy.guard_copy, manages_app=True),
    Scenario("instance_management.copy_content", "Exclude saves, mods, config and playtime", partial(copy.exercise, mode="selective"), manages_app=True),
    Scenario("instance_management.copy_group", "Set a new group and exercise Sheep's palette and icon picker", partial(copy.exercise, mode="group"), manages_app=True),
    Scenario("instance_management.copy_hard_link", "Hard-linked mods with private saves", partial(copy.exercise, mode="hard"), manages_app=True),
    Scenario("instance_management.copy_symbolic_link", "Symlinked mods with private saves", partial(copy.exercise, mode="symbolic"), manages_app=True),
    Scenario("instance_management.copy_reflink", "Clone an instance on the APFS guest", partial(copy.exercise, mode="clone"), manages_app=True),
    Scenario("instance_management.shortcut", "Create a desktop app, verify ownership and stale Sheep activation", partial(shortcut.exercise, mode="desktop"), manages_app=True),
    Scenario("instance_management.shortcut_duplicate_roots", "Protect a registered shortcut when a second folder hides an identical instance",
             creation_root.shortcut_roots, manages_app=True),
    Scenario("instance_management.shortcut_destinations", "Cancel the folder picker, protect a conflicting file and verify custom and Applications shortcuts",
             shortcut.destinations, manages_app=True),
    Scenario("instance_management.shortcut_target", "Write a server Quick Play shortcut without connecting", partial(shortcut.exercise, mode="target"), manages_app=True),
    Scenario("instance_management.shortcut_options", "Pin a saved account and preserve the default", partial(shortcut.exercise, mode="options"), manages_app=True),
    Scenario("instance_management.shortcut_delete", "Cancel, then delete an instance and verify registered shortcut cleanup", partial(shortcut.exercise, mode="delete"), manages_app=True),
    Scenario("instance_management.shortcut_launch", "Start Minecraft through the saved shortcut and exit from the title screen", partial(shortcut.exercise, mode="launch"), manages_app=True, game=True),
    Scenario("instance_management.shortcut_world", "Create a disposable world and reopen it via Quick Play", partial(shortcut.exercise, mode="world"), manages_app=True, game=True),
    Scenario("instance_management.shortcut_secondary", "Launch with the other saved account without changing the default", partial(shortcut.exercise, mode="secondary"), manages_app=True, game=True),
    Scenario(RENAME.id, RENAME.description, partial(library.rename_folder, physical=False), manages_app=True),
)


def select(names, *, accounts_only=False, offline=False):
    if offline:
        return (RENAME,)
    if accounts_only:
        return (SESSION,)
    if not names:
        raise ValueError("Select a feature with --scenario or use --accounts")
    choices = {c.id for c in CASES}
    names = set(names)
    live = {"accounts.skin_apply", "accounts.skin_reset"}
    if names & live:
        if names - live - {SESSION.id}:
            raise ValueError("Run the live skin checks separately from other scenarios")
        names.update(live)
    if "accounts.instance_profile" in names:
        names.update(case for case in choices if case.startswith("accounts.instance_profile_"))
    if "shortcuts" in names:
        names.remove("shortcuts")
        names.update(case for case in choices if case.startswith("instance_management.shortcut"))
    unknown = names - choices - {name.split(".")[0] for name in choices}
    if unknown:
        raise ValueError("Unknown scenario or area: " + ", ".join(sorted(unknown)))
    explicit_only = (*CHOOSER, *MOVES, *ACCOUNT_OPT_IN, REAL_ARCHIVES, *ARCHIVE_CLIENTS)
    return tuple(c for c in CASES if c is SESSION or c.id in names or
                 (c not in explicit_only and c.id.split(".")[0] in names))


def exercise_app(ui, case):
    if case.game:
        shortcut_game.wait_before_launch(ui)
    app = "sheep"
    if case.manages_app:
        isolated = case.id.startswith("launching.environment_") or case.id in {
            "workspace.application_icon",
            "workspace.library_icon",
            "workspace.library_background_menu",
            "workspace.clear_metadata",
            "workspace.close_window",
            "workspace.close_pending_game",
            "workspace.fullscreen",
            "workspace.fullscreen_tab_bar",
            "workspace.forward_launch_validation",
            "workspace.link_modrinth",
            "workspace.quit",
            "mod_loaders.refresh_minecraft_catalog",
            "instance_management.refresh",
            "instance_management.refresh_active",
            "instance_management.rename",
            "instance_management.rename_folder",
            "instance_settings.wrapper",
            "launcher_settings.environment_routing",
            "launcher_settings.pane_active_edges",
            "launcher_settings.inactive_pane_opacity",
            "launcher_settings.glass_controls",
            "workspace.pane_float",
            "workspace.pane_title_drag",
            "modpacks.archive_drag_drop",
            "modpacks.archive_drop_batch",
            "modpacks.atlauncher_dependencies",
            "modpacks.atlauncher_extraction_order",
            "modpacks.export_quit",
            "modpacks.export_instance_zip",
            "modpacks.ftb_app_import",
            "modpacks.technic_install_zip",
            "modpacks.modrinth",
            "modpacks.open_modrinth_catalog",
            "modpacks.remote_modrinth_project",
        }
        with archives.single_pane(ui, app) if isolated else nullcontext():
            case.action(ui, app)
        return
    if case is RENAME:
        if case.action(ui, app) != rename.NEW_NAME:
            raise AssertionError("Unexpected persisted display name")
        return
    ui.launch(app)
    if case.id in ("launcher_settings.general", "launcher_settings.minecraft_open", "workspace.new_tab"):
        ui.ax(app).get_by_id("instance/Seed", name=rename.ORIGINAL_NAME).wait_until_visible(45)
    else:
        ui.wait(rename.ORIGINAL_NAME, timeout=45)
    case.action(ui, app)
    ui.capture(f"{case.id}-{app}")
    ui.stop(app, menu=False)


def run_suite(ui, cases, *, authenticated, record):
    if record:
        from checklist import update
    ui.workflow_results = {}
    session = SESSION
    app = "sheep"
    if authenticated and (not cases or cases[0] is not session):
        raise ValueError("Signed-in runs must start with the account check")
    if record and not authenticated:
        raise ValueError("Only signed-in runs may record results")
    with (
        accounts.preserve_default(ui) if authenticated else nullcontext(),
        preserve_workspace(ui, app, session=True) if record else nullcontext(),
    ):
        failures = []
        for case in cases:
            print(f"RUN {case.id}", flush=True)
            outcome = "Passed"
            try:
                if case is session:
                    check_profiles = any(c.id in PROFILE_CHECKS for c in cases)
                    accounts.verify_profiles(ui, remember=True, check_profiles=check_profiles)
                    clear_metadata.recover_interrupted(ui)
                    ui.shell('cd "$HOME/SheepQA" && /bin/bash runtime/guest.sh sheep reset')
                    case.action(ui, check_profiles=check_profiles)
                else:
                    exercise_app(ui, case)
            except (AssertionError, RuntimeError, TimeoutError) as error:
                failures.append(f"{case.id}/{app}")
                result = "Failed" if isinstance(error, AssertionError) else "Blocked"
                if outcome != "Failed":
                    outcome = result
                if isinstance(error, AXError):
                    root = Path(__file__).resolve().parent
                    sites = []
                    for frame, number in traceback.walk_tb(error.__traceback__):
                        path = Path(frame.f_code.co_filename).resolve()
                        if path.is_relative_to(root) and path != root / "__init__.py":
                            sites.append(f"{path.relative_to(root)}:{number}")
                    if sites:
                        print("AX scenario location " + " -> ".join(sites[-2:]), flush=True)
                print(f"{result.upper()} {case.id} ({app}): {error}", flush=True)
                if record:
                    update(case.id, outcome)
                if case is session:
                    raise
                ui.capture(f"{case.id}-{app}-failure")
                if ui.process and ui.process.poll() is None:
                    try:
                        ui.key("esc")
                        ui.stop(app, menu=False)
                    except Exception as cleanup:
                        raise RuntimeError(f"{case.id}/{app}: {error}. Could not close the app safely: {cleanup}") from error
                ui.process = None
            except Exception:
                if record:
                    update(case.id, "Blocked")
                raise
            if authenticated and case is not session:
                # Stop even after a failed interaction if the selected profile changed.
                try:
                    accounts.verify_profiles(ui, check_profiles=case.id in PROFILE_CHECKS)
                except Exception:
                    if record:
                        update(session.id, "Blocked")
                        if outcome == "Passed":
                            update(case.id, "Blocked")
                    raise
            if record:
                update(case.id, outcome)
            if getattr(ui, "qa_rate_limited", False):
                raise RuntimeError("Stopped after a service rate limit.")
            if getattr(ui, "qa_session_blocked", False):
                raise RuntimeError("Stopped after a saved-account launch verification failure.")
            if getattr(ui, "qa_fixture_blocked", False):
                raise RuntimeError("Stopped to preserve a guest fixture for recovery.")
            if outcome != "Passed" and case.id in ("accounts.skin_import_url", "accounts.skin_import_player"):
                raise RuntimeError("Public skin import incomplete. Stopped before another network request.")
            if outcome == "Passed":
                print(f"PASS {case.id}", flush=True)
        if failures:
            raise RuntimeError("Incomplete scenarios: " + ", ".join(failures))
