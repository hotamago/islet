// Extension thăm dò cho bộ kiểm Islet trong shell headless (tools/gnome-headless-test).
// Chạy kịch bản kiểm (fake_daemon.py hoặc real_daemon.py) và cho nó điều khiển shell qua D-Bus
// io.github.hotamago.IsletProbe: nạp Islet, chụp màn hình ảo, xem trạng thái hòn đảo và cửa sổ, bấm phím, chuột.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {ExtensionType} from 'resource:///org/gnome/shell/misc/extensionUtils.js';

const OUT = GLib.getenv('PROBE_OUT');
const ISLET_UUID = 'islet@hotamago.github.io';

const ProbeIface = `
<node>
  <interface name="io.github.hotamago.IsletProbe">
    <method name="Snap"><arg type="s" name="name" direction="in"/></method>
    <method name="Inspect"><arg type="s" name="json" direction="out"/></method>
    <method name="Key"><arg type="s" name="combo" direction="in"/></method>
    <method name="Click"><arg type="s" name="target" direction="in"/><arg type="b" name="found" direction="out"/></method>
    <method name="SetSetting"><arg type="s" name="key" direction="in"/><arg type="v" name="value" direction="in"/></method>
    <method name="SetWallpaper"><arg type="s" name="uri" direction="in"/></method>
    <method name="SetIsletEnabled"><arg type="b" name="enabled" direction="in"/></method>
    <method name="LoadIslet"/>
    <method name="Hover"><arg type="s" name="target" direction="in"/><arg type="b" name="found" direction="out"/></method>
    <method name="LookupApp"><arg type="s" name="id" direction="in"/><arg type="s" name="name" direction="out"/></method>
    <method name="Windows"><arg type="s" name="json" direction="out"/></method>
  </interface>
</node>`;

const KEYS = {
    escape: Clutter.KEY_Escape,
    super: Clutter.KEY_Super_L,
    alt: Clutter.KEY_Alt_L,
    space: Clutter.KEY_space,
};

function findActor(root, pred) {
    if (pred(root))
        return root;
    for (const child of root.get_children()) {
        const found = findActor(child, pred);
        if (found)
            return found;
    }
    return null;
}

const byName = name => a => a.name === name;
const byClass = cls => a => typeof a.has_style_class_name === 'function' && a.has_style_class_name(cls);

function geometry(actor) {
    if (!actor)
        return null;
    const [x, y] = actor.get_transformed_position();
    const [w, h] = actor.get_transformed_size();
    return {visible: actor.visible && actor.mapped, x: Math.round(x), y: Math.round(y),
        w: Math.round(w), h: Math.round(h), opacity: actor.opacity};
}

export default class IsletProbe extends Extension {
    enable() {
        const seat = Clutter.get_default_backend().get_default_seat();
        this._kbd = seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        this._ptr = seat.create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        this._impl = Gio.DBusExportedObject.wrapJSObject(ProbeIface, this);
        this._impl.export(Gio.DBus.session, '/io/github/hotamago/IsletProbe');
        this._nameId = Gio.bus_own_name_on_connection(Gio.DBus.session,
            'io.github.hotamago.IsletProbe', Gio.BusNameOwnerFlags.NONE, null, null);

        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 3000, () => {
            this._start().catch(e =>
                GLib.file_set_contents(`${OUT}/probe-error.txt`, `${e}\n${e.stack}\n`));
            return GLib.SOURCE_REMOVE;
        });
    }

    async _start() {
        if (Main.overview.visible)
            Main.overview.hide();
        // run-headless.sh ghi đường dẫn extension Islet đã dựng và kịch bản kiểm vào config.json.
        const [, bytes] = GLib.file_get_contents(`${OUT}/config.json`);
        this._cfg = JSON.parse(new TextDecoder().decode(bytes));
        // Sự kiện đầu tiên của thiết bị ảo mới tạo có thể bị bỏ qua: gửi trước một lần vô hại.
        const t = () => GLib.get_monotonic_time();
        this._ptr.notify_absolute_motion(t(), 960, 900);
        this._kbd.notify_keyval(t(), Clutter.KEY_Shift_L, Clutter.KeyState.PRESSED);
        this._kbd.notify_keyval(t(), Clutter.KEY_Shift_L, Clutter.KeyState.RELEASED);
        // Kịch bản daemon giả cần Islet có sẵn; kịch bản daemon thật tự gọi LoadIslet sau khi daemon đã lên,
        // để kiểm đường "extension xuất hiện sau daemon".
        if (!this._cfg.driverLoadsIslet)
            await this._loadIslet();
        const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.STDERR_MERGE});
        launcher.set_stdout_file_path(`${OUT}/driver.out`);
        const proc = launcher.spawnv(['python3', '-I', this._cfg.driver, OUT]);
        // Daemon giả chạy xong kịch bản thì tắt shell luôn, khỏi chờ hết giờ.
        proc.wait_async(null, () => {
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000, () => {
                global.context.terminate();
                return GLib.SOURCE_REMOVE;
            });
        });
    }

    disable() {}

    async _loadIslet() {
        const mgr = Main.extensionManager;
        const ext = mgr.createExtensionObject(ISLET_UUID, Gio.File.new_for_path(this._cfg.extDir),
            ExtensionType.PER_USER);
        await mgr.loadExtension(ext);
        mgr.enableExtension(ISLET_UUID);
    }

    async LoadIsletAsync(_params, invocation) {
        try {
            await this._loadIslet();
            invocation.return_value(null);
        } catch (e) {
            invocation.return_dbus_error('io.github.hotamago.IsletProbe.Error', `${e}`);
        }
    }

    Hover(target) {
        const t = () => GLib.get_monotonic_time();
        if (target === 'away') {
            this._ptr.notify_absolute_motion(t(), 960, 1060);
            return true;
        }
        const actor = findActor(Main.layoutManager.uiGroup, a => a.name === target || byClass(target)(a));
        if (!actor || !actor.mapped)
            return false;
        const [x, y] = actor.get_transformed_position();
        const [w, h] = actor.get_transformed_size();
        this._ptr.notify_absolute_motion(t(), x + w / 2, y + h / 2);
        return true;
    }

    LookupApp(id) {
        return Shell.AppSystem.get_default().lookup_app(id)?.get_name() ?? '';
    }

    Windows() {
        const wins = global.display.list_all_windows()
            .filter(w => w.get_window_type() === Meta.WindowType.NORMAL)
            .map(w => ({title: w.get_title(), minimized: w.minimized, workspace: w.get_workspace()?.index() ?? -1}));
        return JSON.stringify(wins);
    }

    _log(line) {
        const f = Gio.File.new_for_path(`${OUT}/probe.log`);
        const out = f.append_to(Gio.FileCreateFlags.NONE, null);
        out.write_all(new TextEncoder().encode(`${line}\n`), null);
        out.close(null);
    }

    async SnapAsync([name], invocation) {
        try {
            const file = Gio.File.new_for_path(`${OUT}/${name}.png`);
            const stream = file.replace(null, false, Gio.FileCreateFlags.NONE, null);
            const shooter = new Shell.Screenshot();
            await new Promise((res, rej) => shooter.screenshot(false, stream, (o, r) => {
                try {
                    o.screenshot_finish(r);
                    res();
                } catch (e) {
                    rej(e);
                }
            }));
            stream.close(null);
            invocation.return_value(null);
        } catch (e) {
            invocation.return_dbus_error('io.github.hotamago.IsletProbe.Error', `${e}`);
        }
    }

    Inspect() {
        const ui = Main.layoutManager.uiGroup;
        const pill = findActor(ui, byName('islet-pill'));
        const card = findActor(ui, byName('islet-card-frame'));
        const text = a => (a && a.mapped ? a.text : null);
        const ext = Main.extensionManager.lookup(ISLET_UUID);
        const focus = global.display.focus_window;
        return JSON.stringify({
            extState: ext?.state ?? null,
            // Kiểu chuyển động của quả cầu (listen/busy/calm), đọc thẳng từ extension.
            orbMode: ext?.stateObj?._overlay?._animator?.mode ?? null,
            extError: ext?.error ?? null,
            pill: geometry(pill),
            card: geometry(card),
            // Chiều cao nội dung thẻ cần (thẻ trong + viền khung), để kiểm thẻ không bị cắt.
            cardNeed: card && card.mapped
                ? Math.round(card.get_first_child().get_preferred_height(card.get_first_child().width)[1] +
                    card.get_theme_node().get_vertical_padding())
                : null,
            pillText: pill ? text(findActor(pill, byClass('islet-pill-text'))) : null,
            statusIcon: pill ? (a => (a && a.mapped ? a.icon_name : null))(findActor(pill, byClass('islet-status-icon')))
                : null,
            reply: card ? text(findActor(card, byClass('islet-reply'))) : null,
            query: card ? text(findActor(card, byClass('islet-card-query'))) : null,
            confirmTitle: card ? text(findActor(card, byClass('islet-card-title'))) : null,
            hint: card ? text(findActor(card, byClass('islet-hint'))) : null,
            detail: card ? text(findActor(card, byClass('islet-detail'))) : null,
            buttons: card ? findActor(card, byClass('islet-buttons'))?.visible : null,
            focus: focus ? focus.get_title() : null,
            focusMaximized: focus ? focus.is_maximized() : null,
            focusFullscreen: focus ? focus.is_fullscreen() : null,
            focusMinimized: focus ? focus.minimized : null,
            workspace: global.workspace_manager.get_active_workspace_index(),
            nWorkspaces: global.workspace_manager.get_n_workspaces(),
            overview: Main.overview.visible,
            screenshotUI: Main.screenshotUI?.visible ?? null,
            panelBottom: Main.layoutManager.panelBox.visible
                ? Main.layoutManager.panelBox.y + Main.layoutManager.panelBox.height : 0,
            bannerBlocked: Main.messageTray._bannerBlocked,
            monitor: Main.layoutManager.primaryMonitor
                ? {w: Main.layoutManager.primaryMonitor.width, h: Main.layoutManager.primaryMonitor.height}
                : null,
        });
    }

    Key(combo) {
        const names = combo.toLowerCase().split('+');
        const t = () => GLib.get_monotonic_time();
        for (const n of names)
            this._kbd.notify_keyval(t(), KEYS[n], Clutter.KeyState.PRESSED);
        for (const n of names.reverse())
            this._kbd.notify_keyval(t(), KEYS[n], Clutter.KeyState.RELEASED);
    }

    Click(target) {
        const ui = Main.layoutManager.uiGroup;
        const actor = findActor(ui, a => a.name === target || byClass(target)(a));
        if (!actor || !actor.mapped)
            return false;
        const [x, y] = actor.get_transformed_position();
        const [w, h] = actor.get_transformed_size();
        const t = () => GLib.get_monotonic_time();
        // Di chuột tới trước, đợi một nhịp cho shell nhận vị trí mới rồi mới bấm, như người thật.
        this._ptr.notify_absolute_motion(t(), x + w / 2, y + h / 2);
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 150, () => {
            const picked = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x + w / 2, y + h / 2);
            const [px, py] = global.get_pointer();
            this._log(`click ${target} at ${Math.round(x + w / 2)},${Math.round(y + h / 2)} pointer=${px},${py} ` +
                `picked=${picked?.name ?? ''}/${picked?.style_class ?? ''} reactive=${actor.reactive}`);
            this._ptr.notify_button(t(), Clutter.BUTTON_PRIMARY, Clutter.ButtonState.PRESSED);
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 60, () => {
                this._ptr.notify_button(t(), Clutter.BUTTON_PRIMARY, Clutter.ButtonState.RELEASED);
                return GLib.SOURCE_REMOVE;
            });
            return GLib.SOURCE_REMOVE;
        });
        return true;
    }

    SetIsletEnabled(enabled) {
        if (enabled)
            Main.extensionManager.enableExtension(ISLET_UUID);
        else
            Main.extensionManager.disableExtension(ISLET_UUID);
    }

    SetSetting(key, value) {
        const ext = Main.extensionManager.lookup(ISLET_UUID);
        ext.stateObj.getSettings().set_value(key, value);
    }

    // Đặt hình nền của phiên ẩn (dconf tạm), dùng cho ảnh demo. Không đụng phiên thật.
    SetWallpaper(uri) {
        const bg = new Gio.Settings({schema_id: 'org.gnome.desktop.background'});
        bg.set_string('picture-uri', uri);
        bg.set_string('picture-uri-dark', uri);
        bg.set_string('picture-options', 'zoom');
    }
}
