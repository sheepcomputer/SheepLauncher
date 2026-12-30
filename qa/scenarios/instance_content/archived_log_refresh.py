# SPDX-License-Identifier: GPL-3.0-only
"""Check plain and compressed archived-log reload in a tagged instance."""

from .world_refresh import guest_check
from ..engine import held_engine
from ..instance_management.copy import fixture
from ..launcher_settings.console_settings import saved_console_preferences


def exercise(ui, app):
    with (saved_console_preferences(ui, app) as settings,
          fixture(ui, app, "archived_log_refresh", unique=True) as root):
        guest_check(ui, settings + """
            sed -Ei '' '/^ConsoleAsPane=/d' "$local_cfg"
            echo ConsoleAsPane=false >> "$local_cfg"
        """, "Could not open the archived log in the editor")
        base = root + r'''
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            cd WoolSource/.minecraft
            set -o pipefail
        '''
        guest_check(ui, base + r'''
            mkdir logs
            printf 'Initial synthetic line\n' > logs/first.log
            printf 'Initial synthetic line\n' | gzip -c > logs/second.log.gz
        ''', "Could not create the disposable plain and gzip logs")
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/WoolSource").click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Other Logs", name="Other Logs").click()
        ax.get_by_id("editor-nav-Other Logs", name="Other Logs, selected").wait_until_visible()
        print("Used the visible existing log row and viewer launch controls.", flush=True)
        reload = ax.get_by_id("archived-log-reload", name="Reload")
        loading = ax.get_by_id("archived-log-loading", name="Loading log…")
        output = ax.get_by_id("console-output", name="Console output")
        filter_field = ax.get_by_id("archived-log-filter", name="Find in console")
        no_match = ax.get_by_id("console-search-status", name="No matching log lines.")
        match = ax.get_by_id("console-search-status", name="Match 1 of 1")
        find_next = ax.get_by_id("console-next")
        error = ax.get_by_id("archived-log-error")
        for name, writer in (("first.log", "cat"), ("second.log.gz", "gzip -c")):
            print("Archive opening", "plain" if writer == "cat" else "gzip", flush=True)
            view = ax.get_by_role("AXButton", name=f"View {name}").wait_until_actionable()
            with held_engine(ui):
                view.click()
                loading.run("visible", role="AXProgressIndicator")
                reload.expect_disabled()
                output.expect_absent(0)
            reload.wait_until_actionable()
            loading.expect_absent()
            output.wait_until_visible()
            ax.get_by_id("console-follow", name="Pause").expect_checked()
            print("Archive initial loading and recovery verified.", flush=True)
            if not {"AXButton", "id", "AXPress"}.issubset(reload.inspect()):
                raise AssertionError("Reload should be an identified, actionable AX button.")
            filter_field.fill("Initial synthetic line")
            find_next.click()
            match.wait_until_visible()
            guest_check(ui, base + f"""
                printf 'Initial synthetic line\\n' | cmp -s - <({'cat' if writer == 'cat' else 'gzip -dc'} logs/{name})
            """, "Opening an archived log changed the source content")
            filter_field.fill("synthetic revision")
            find_next.click()
            no_match.wait_until_visible()
            guest_check(ui, base + f'''
                printf 'Updated synthetic revision\n' | {writer} > logs/{name}
                cp logs/{name} saved-log
            ''', "Could not replace the disposable log")
            no_match.wait_until_visible()
            # A refresh keeps the previous text available until the read finishes.
            with held_engine(ui):
                reload.click()
                output.wait_until_visible()
                reload.expect_disabled()
                loading.expect_absent(0)
                ax.get_by_id("archived-log-empty").expect_absent(0)
                no_match.wait_until_visible()
                filter_field.run("value", value="synthetic revision")
            reload.wait_until_actionable()
            print("Archive retained its previous output during reload.", flush=True)
            find_next.click()
            match.wait_until_visible()
            filter_field.run("value", value="synthetic revision")
            guest_check(ui, base + f"cmp -s saved-log logs/{name}", "Reload changed the archived log")

            guest_check(ui, base + f"mv logs/{name} parked-log", "Could not park the disposable log")
            reload.click()
            error.wait_until_visible()
            print("Archive error visible.", flush=True)
            if "AXGroup" not in error.inspect():
                raise AssertionError("A failed log reload should expose an accessible alert.")
            reload.wait_until_actionable()
            filter_field.run("value", value="synthetic revision")
            no_match.expect_absent()
            filter_field.fill("synthetic recovery")
            find_next.click()
            no_match.wait_until_visible()
            guest_check(ui, base + f'''
                printf 'Restored synthetic recovery\n' | {writer} > parked-log
                mv parked-log logs/{name}
                cp logs/{name} saved-log
            ''', "Could not restore the disposable log")
            reload.click()
            error.expect_absent()
            reload.wait_until_actionable()
            find_next.click()
            match.wait_until_visible()
            guest_check(ui, base + f"cmp -s saved-log logs/{name}", "Retry changed the archived log")
            filter_field.run("value", value="synthetic recovery")
            if writer == "cat":
                filter_field.fill("")
                guest_check(ui, base + f": > logs/{name}", "Could not empty the disposable file")
                reload.click()
                ax.get_by_id("archived-log-empty", name="Empty log").wait_until_visible()
                guest_check(ui, base + f"test -f logs/{name} && test ! -s logs/{name}", "Empty file changed")
                print("Archive empty status verified.", flush=True)
            ax.get_by_id("history-back", name="Back").click()

        print("Plain and gzip reload preserved the filter and disk contents, and retried after a missing file.",
              flush=True)
        ui.stop(app, menu=False)
