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
        'launch_script_keeps_legacy_session_and_user_type_distinctions'
    ))
    Invoke-FocusedTests ($engine + @('windows_jvm_launch_protocol', '--', '--ignored'))
    Invoke-FocusedTests ($desktop + @(
        '--', 'backend::shortcut::', 'windows_game_', 'windows_preferences_',
        'windows_sign_in_', 'windows_language_', 'windows_taskbar_', 'windows_background_',
        'windows_picker_', 'windows_screenshot_', 'keybindings::windows_default_bindings_are_valid'
    ))
    if ($InteractiveDesktop) {
        Invoke-FocusedTests ($desktop + @('windows_webview_render', '--', '--ignored'))
        Invoke-FocusedTests ($desktop + @('windows_picker_native_multiselect_and_cancel', '--', '--ignored'))
    }
} finally {
    $env:SHEEP_TEST_JARS = $previousJars
    Pop-Location
}
