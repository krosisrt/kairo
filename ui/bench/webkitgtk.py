"""The grid's bench in WebKitGTK 4.1, the web view of Skein on Linux (SKEIN-68).

webkitgtk.py <dist folder> <screenshot.png>: under Xvfb or a desktop; xdotool turns the wheel.
Prints one JSON line a phase; exits 1 when the page never finishes.
"""
import functools, http.server, json, subprocess, sys, threading
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2

dist, shot = sys.argv[1:3]


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=dist))
threading.Thread(target=server.serve_forever, daemon=True).start()
done = False


def wheel():
    subprocess.Popen(["xdotool", "mousemove", "700", "450", "click", "--repeat", "75", "--delay", "35", "5"])


def message(_m, result):
    global done
    m = json.loads(result.get_js_value().to_string())
    if m["what"] == "wheel":
        wheel()
    elif m["what"] == "wheel-end":
        subprocess.run(["import", "-window", "root", shot], check=False)
    elif m["what"] == "done":
        done = True
        Gtk.main_quit()
    else:
        print(json.dumps(m["data"]), flush=True)


manager = WebKit2.UserContentManager()
manager.connect("script-message-received::bench", message)
manager.register_script_message_handler("bench")
view = WebKit2.WebView.new_with_user_content_manager(manager)
window = Gtk.Window()
window.set_default_size(1400, 900)
window.add(view)
window.show_all()
print(json.dumps({"webkitgtk": f"{WebKit2.get_major_version()}.{WebKit2.get_minor_version()}.{WebKit2.get_micro_version()}"}))
view.load_uri(f"http://127.0.0.1:{server.server_port}/index.html")
GLib.timeout_add_seconds(180, Gtk.main_quit)
Gtk.main()
sys.exit(0 if done else 1)
