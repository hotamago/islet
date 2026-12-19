// Dịch vụ io.github.hotamago.Islet.Shell1 chạy trong shell.
// Chỉ nhận lệnh từ tiến trình đang giữ tên daemon (so unique name), nơi khác bị AccessDenied.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import {
    DAEMON_NAME, ERROR_ACCESS_DENIED, ERROR_FAILED, ERROR_UNKNOWN_ACTION,
    SHELL_NAME, SHELL_PATH, ShellIface,
} from './dbus.js';
import {listApps} from './actions.js';

function toVardict(obj) {
    const out = {};
    for (const [k, v] of Object.entries(obj)) {
        if (v === undefined || v === null)
            continue;
        if (typeof v === 'boolean')
            out[k] = new GLib.Variant('b', v);
        else if (typeof v === 'number')
            out[k] = Number.isInteger(v) ? new GLib.Variant('x', v) : new GLib.Variant('d', v);
        else
            out[k] = new GLib.Variant('s', `${v}`);
    }
    return out;
}

export class ShellService {
    /**
     * @param {object} params
     * @param {() => string|null} params.daemonOwner - unique name của daemon hiện tại
     * @param {Map<string, Function>} params.actions - bảng hành động từ createActions()
     */
    constructor({daemonOwner, actions}) {
        this._daemonOwner = daemonOwner;
        this._actions = actions;
        this._impl = Gio.DBusExportedObject.wrapJSObject(ShellIface, this);
        this._impl.export(Gio.DBus.session, SHELL_PATH);
        this._nameId = Gio.bus_own_name_on_connection(
            Gio.DBus.session, SHELL_NAME, Gio.BusNameOwnerFlags.NONE, null,
            () => console.warn(`Islet: không giữ được tên ${SHELL_NAME} (đã có tiến trình khác giữ?)`));
    }

    async _authorized(invocation) {
        const sender = invocation.get_sender();
        if (sender && sender === this._daemonOwner())
            return true;
        // Daemon vừa lấy tên và gọi ngay có thể tới trước tín hiệu báo chủ mới: hỏi thẳng bus cho chắc.
        try {
            const reply = await Gio.DBus.session.call(
                'org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'GetNameOwner',
                new GLib.Variant('(s)', [DAEMON_NAME]), new GLib.VariantType('(s)'),
                Gio.DBusCallFlags.NONE, 2000, null);
            const [owner] = reply.deepUnpack();
            if (sender === owner)
                return true;
        } catch {
            // Không ai giữ tên daemon: từ chối.
        }
        invocation.return_dbus_error(ERROR_ACCESS_DENIED,
            'Chỉ daemon io.github.hotamago.Islet được gọi dịch vụ này');
        return false;
    }

    async RunAsync([action, args], invocation) {
        if (!await this._authorized(invocation))
            return;
        const fn = this._actions.get(action);
        if (!fn) {
            invocation.return_dbus_error(ERROR_UNKNOWN_ACTION, `Không có hành động “${action}”`);
            return;
        }
        const plain = {};
        for (const [k, v] of Object.entries(args ?? {}))
            plain[k] = v instanceof GLib.Variant ? v.recursiveUnpack() : v;
        try {
            const result = await fn(plain);
            invocation.return_value(new GLib.Variant('(a{sv})', [toVardict(result)]));
        } catch (e) {
            console.error(`Islet: hành động ${action} lỗi: ${e.message}`);
            invocation.return_dbus_error(ERROR_FAILED, e.message);
        }
    }

    async ListAppsAsync(_params, invocation) {
        if (!await this._authorized(invocation))
            return;
        try {
            invocation.return_value(new GLib.Variant('(a(ss))', [listApps()]));
        } catch (e) {
            invocation.return_dbus_error(ERROR_FAILED, e.message);
        }
    }

    destroy() {
        if (this._nameId) {
            Gio.bus_unown_name(this._nameId);
            this._nameId = 0;
        }
        this._impl?.unexport();
        this._impl = null;
    }
}
