// Biểu tượng nhỏ của Islet trên thanh trên cùng GNOME: xem trạng thái, gọi nhanh, gõ câu hỏi,
// tạm tắt micro (riêng tư), bật/tắt nhanh chế độ YOLO và mở thẳng cửa sổ Cài đặt.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

import {DAEMON_NAME, DAEMON_PATH} from './dbus.js';

const SETTINGS_IFACE = 'io.github.hotamago.Islet1.Settings';

function unpackDict(dict) {
    const out = {};
    for (const [k, v] of Object.entries(dict ?? {}))
        out[k] = v instanceof GLib.Variant ? v.recursiveUnpack() : v;
    return out;
}

export const IsletIndicator = GObject.registerClass(
class IsletIndicator extends PanelMenu.Button {
    _init({daemon, onActivate, onType, onOpenPrefs}) {
        super._init(0.0, 'Islet');
        this._daemon = daemon;
        this._onActivate = onActivate;
        this._onType = onType;
        this._onOpenPrefs = onOpenPrefs;
        this._settingsProxy = null;
        this._settingsSignals = [];
        this._settingsCancellable = null;
        this._agentLabel = '';
        this._yolo = false;
        this._updating = false;

        this._icon = new St.Icon({
            icon_name: 'audio-input-microphone-symbolic',
            style_class: 'system-status-icon islet-panel-icon',
        });
        this.add_child(this._icon);

        this._statusItem = new PopupMenu.PopupMenuItem('Islet · Đang kiểm tra…', {reactive: false});
        this.menu.addMenuItem(this._statusItem);
        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        this._activateItem = new PopupMenu.PopupMenuItem('Gọi Islet ngay');
        this._activateItem.connect('activate', () => this._onActivate?.());
        this.menu.addMenuItem(this._activateItem);

        this._typeItem = new PopupMenu.PopupMenuItem('Gõ câu hỏi…');
        this._typeItem.connect('activate', () => this._onType?.());
        this.menu.addMenuItem(this._typeItem);

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        this._micItem = new PopupMenu.PopupSwitchMenuItem('Tạm tắt micro (Riêng tư)', false);
        this._micItem.connect('toggled', (_item, state) => {
            if (this._updating)
                return;
            this._daemon.setMicPaused(state).catch(e => {
                console.warn(`Islet: đặt trạng thái micro lỗi: ${e.message}`);
                this._syncUi();
            });
        });
        this.menu.addMenuItem(this._micItem);

        this._yoloItem = new PopupMenu.PopupSwitchMenuItem('Chế độ YOLO', false);
        this._yoloItem.connect('toggled', (_item, state) => {
            if (this._updating)
                return;
            this._setYolo(state);
        });
        this.menu.addMenuItem(this._yoloItem);

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        this._prefsItem = new PopupMenu.PopupMenuItem('Cài đặt Islet…');
        this._prefsItem.connect('activate', () => this._onOpenPrefs?.());
        this.menu.addMenuItem(this._prefsItem);

        this._daemonIds = [
            this._daemon.connect('appeared', () => {
                this._connectSettings();
                this._syncUi();
            }),
            this._daemon.connect('vanished', () => {
                this._dropSettings();
                this._agentLabel = '';
                this._yolo = false;
                this._syncUi();
            }),
            this._daemon.connect('mic-paused', () => this._syncUi()),
        ];

        if (this._daemon.connected)
            this._connectSettings();
        this._syncUi();
    }

    _connectSettings() {
        this._dropSettings();
        this._settingsCancellable = new Gio.Cancellable();
        const cancellable = this._settingsCancellable;
        Gio.DBusProxy.new(Gio.DBus.session, Gio.DBusProxyFlags.DO_NOT_AUTO_START, null,
            DAEMON_NAME, DAEMON_PATH, SETTINGS_IFACE, cancellable, (_src, res) => {
                if (cancellable.is_cancelled())
                    return;
                let proxy;
                try {
                    proxy = Gio.DBusProxy.new_finish(res);
                } catch (e) {
                    console.warn(`Islet: không nối được Settings D-Bus: ${e.message}`);
                    return;
                }
                this._settingsProxy = proxy;
                this._settingsSignals.push(proxy.connect('g-signal', (_p, _s, name, params) => {
                    if (name === 'AgentChanged') {
                        const info = unpackDict(params.deepUnpack()[0]);
                        this._applyAgent(info);
                    }
                }));
                this._refreshAgent();
            });
    }

    _refreshAgent() {
        if (!this._settingsProxy)
            return;
        this._settingsProxy.call('GetAgent', null, Gio.DBusCallFlags.NONE, -1, null, (proxy, res) => {
            try {
                const [info] = proxy.call_finish(res).deepUnpack();
                this._applyAgent(unpackDict(info));
            } catch (e) {
                if (!/UnknownMethod|No such interface/.test(e.message ?? ''))
                    console.warn(`Islet: đọc trạng thái agent lỗi: ${e.message}`);
            }
        });
    }

    _setYolo(enabled) {
        if (!this._settingsProxy) {
            this._syncUi();
            return;
        }
        const dict = {yolo: GLib.Variant.new_boolean(!!enabled)};
        const params = GLib.Variant.new_tuple([new GLib.Variant('a{sv}', dict)]);
        this._settingsProxy.call('SetAgent', params, Gio.DBusCallFlags.NONE, -1, null, (proxy, res) => {
            try {
                const [info] = proxy.call_finish(res).deepUnpack();
                this._applyAgent(unpackDict(info));
            } catch (e) {
                console.warn(`Islet: bật/tắt YOLO lỗi: ${e.message}`);
                this._syncUi();
            }
        });
    }

    _applyAgent(info) {
        this._agentLabel = info.label || info.agent || '';
        this._yolo = !!info.yolo;
        this._syncUi();
    }

    _syncUi() {
        const running = this._daemon.connected;
        const paused = !!this._daemon.micPaused;
        this._updating = true;
        this._micItem.setToggleState(paused);
        this._micItem.setSensitive(running);
        this._yoloItem.setToggleState(this._yolo);
        this._yoloItem.setSensitive(running && !!this._settingsProxy);
        this._activateItem.setSensitive(running);
        this._typeItem.setSensitive(running);
        this._updating = false;

        if (!running) {
            this._icon.icon_name = 'microphone-disabled-symbolic';
            this._icon.opacity = 130;
            this._statusItem.label.text = 'Islet · Daemon chưa chạy';
        } else if (paused) {
            this._icon.icon_name = 'microphone-disabled-symbolic';
            this._icon.opacity = 180;
            this._statusItem.label.text = 'Islet · Tạm tắt micro';
        } else {
            this._icon.icon_name = 'audio-input-microphone-symbolic';
            this._icon.opacity = 255;
            const who = this._agentLabel ? ` (${this._agentLabel})` : '';
            const yolo = this._yolo ? ' · YOLO' : '';
            this._statusItem.label.text = `Islet · Sẵn sàng${who}${yolo}`;
        }
    }

    _dropSettings() {
        this._settingsCancellable?.cancel();
        this._settingsCancellable = null;
        if (this._settingsProxy) {
            for (const id of this._settingsSignals)
                this._settingsProxy.disconnect(id);
        }
        this._settingsSignals = [];
        this._settingsProxy = null;
    }

    destroy() {
        for (const id of this._daemonIds)
            this._daemon.disconnect(id);
        this._daemonIds = [];
        this._dropSettings();
        super.destroy();
    }
});
