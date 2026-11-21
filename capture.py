"""Renode capture sequence for HW Tools.

Run from xous-dev-toolkit:
    python3 scripts/renode_capture.py --app hwtools --script ../precursor-hwtools/capture.py

Contract: run(ctl, outdir) -> number of failed steps. The app is already launched.
It only reads: it opens the confirmation screens to photograph them but always
cancels with Backspace, so no GPIO or UART write is ever issued. Not yet run.
"""
import os


def run(ctl, outdir) -> int:
    failures = 0

    def shot(name):
        nonlocal failures
        if not ctl.try_screenshot(os.path.join(outdir, name)):
            failures += 1

    shot("01_system.png")
    ctl.timed_key("F2", after=1.0)  # GPIO tab
    ctl.timed_key("Down", after=1.0)
    ctl.timed_key("Down", after=1.0)
    shot("02_gpio.png")
    ctl.timed_key("F3", after=1.0)  # UART mux tab
    shot("03_uart.png")
    ctl.timed_key("k", after=1.0)  # asks to route the UART to Kernel
    shot("04_confirm.png")
    ctl.timed_key("BackSpace", after=1.0)  # cancel: nothing is written
    ctl.timed_key("F1", after=1.0)
    return failures
