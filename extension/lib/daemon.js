// Theo dõi daemon Islet trên bus phiên và giữ proxy tới nó.
// Phát 'appeared'/'vanished' khi daemon lên/xuống, chuyển tiếp các tín hiệu của daemon.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

import {DAEMON_NAME, DAEMON_PATH, DaemonIface} from './dbus.js';

const DaemonProxy = Gio.DBusProxy.makeProxyWrapper(DaemonIface);

function unpackDict(dict) {
    const out = {};
    for (const [k, v] of Object.entries(dict ?? {}))
        out[k] = v instanceof GLib.Variant ? v.recursiveUnpack() : v;
    return out;
}

export class DaemonClient extends Signals.EventEmitter {
    constructor() {
        super();
        this._owner = null;
        this._micPaused = false;
        this._proxy = null;
        this._proxySignals = [];
        this._cancellable = null;
        this._watchId = Gio.bus_watch_name(
            Gio.BusType.SESSION, DAEMON_NAME, Gio.BusNameWatcherFlags.NONE,
            (_conn, _name, owner) => this._onAppeared(owner),
            () => this._onVanished());
    }

    /** Unique name của tiến trình đang giữ tên daemon, hoặc null. */
    get owner() {
        return this._owner;
    }

    get connected() {
        return this._proxy !== null;
    }

    get micPaused() {
        return this._micPaused;
    }

    _onAppeared(owner) {
        this._dropProxy();
        this._owner = owner;
        this._cancellable = new Gio.Cancellable();
        const cancellable = this._cancellable;
        // Khởi tạo bất đồng bộ để không chặn shell.
        new DaemonProxy(Gio.DBus.session, DAEMON_NAME, DAEMON_PATH, (proxy, error) => {
            if (cancellable.is_cancelled())
                return;
            if (error) {
                console.warn(`Islet: không tạo được proxy tới daemon: ${error.message}`);
                return;
            }
            this._proxy = proxy;
            this._proxySignals = [
                proxy.connectSignal('StateChanged', (_p, _s, [state, data]) =>
                    this.emit('state-changed', state, unpackDict(data))),
                proxy.connectSignal('Level', (_p, _s, [level]) => this.emit('level', level)),
                proxy.connectSignal('Transcript', (_p, _s, [text, final]) =>
                    this.emit('transcript', text, final)),
                proxy.connectSignal('ReplyDelta', (_p, _s, [text]) => this.emit('reply-delta', text)),
                proxy.connectSignal('Speaking', (_p, _s, [speaking]) => this.emit('speaking', speaking)),
                proxy.connectSignal('MicPaused', (_p, _s, [paused]) => {
                    this._micPaused = !!paused;
                    this.emit('mic-paused', this._micPaused);
                }),
                proxy.connectSignal('UpdateAvailable', (_p, _s, [version, url]) => {
                    this.emit('update-available', version, url);
                }),
            ];
            this._micPaused = !!proxy.MicPaused;
            this.emit('appeared', proxy.State ?? 'idle');
            this.emit('mic-paused', this._micPaused);
        }, cancellable, Gio.DBusProxyFlags.DO_NOT_AUTO_START);
    }

    _onVanished() {
        const wasKnown = this._owner !== null;
        this._dropProxy();
        this._owner = null;
        if (wasKnown)
            this.emit('vanished');
    }

    _dropProxy() {
        this._cancellable?.cancel();
        this._cancellable = null;
        if (this._proxy) {
            for (const id of this._proxySignals)
                this._proxy.disconnectSignal(id);
        }
        this._proxySignals = [];
        this._proxy = null;
    }

    _call(method, ...args) {
        if (!this._proxy)
            return Promise.reject(new Error('daemon Islet chưa chạy'));
        return this._proxy[`${method}Async`](...args);
    }

    activate() {
        return this._call('Activate');
    }

    cancel() {
        return this._call('Cancel');
    }

    respond(requestId, choice) {
        return this._call('Respond', requestId, choice);
    }

    submitText(text) {
        return this._call('SubmitText', text);
    }

    stopSpeaking() {
        return this._call('StopSpeaking');
    }

    setMicPaused(paused) {
        return this._call('SetMicPaused', !!paused);
    }

    destroy() {
        if (this._watchId) {
            Gio.bus_unwatch_name(this._watchId);
            this._watchId = 0;
        }
        this._dropProxy();
        this._owner = null;
        this.disconnectAll();
    }
}
