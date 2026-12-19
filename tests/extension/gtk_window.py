"""Cửa sổ GTK4 trống có tiêu đề, để bộ kiểm có cửa sổ thật mà chuyển, phóng to, chụp."""
import sys

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk  # noqa: E402


def main() -> None:
    title = sys.argv[1] if len(sys.argv) > 1 else "Islet test"
    app = Gtk.Application(application_id=None)

    def on_activate(a: Gtk.Application) -> None:
        win = Gtk.ApplicationWindow(application=a, title=title, default_width=640, default_height=400)
        win.set_child(Gtk.Label(label=title))
        win.present()

    app.connect("activate", on_activate)
    app.run([])


if __name__ == "__main__":
    main()
