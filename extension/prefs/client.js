// Cầu nối tới interface cài đặt của daemon Islet: io.github.hotamago.Islet1.Settings.
// Chỉ dùng lời gọi bất đồng bộ (trả Promise); lỗi D-Bus thành Error có câu báo tiếng Việt.
// Hợp đồng: docs/design.md, mục "Daemon: cài đặt".

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

export const DAEMON_NAME = 'io.github.hotamago.Islet';
export const DAEMON_PATH = '/io/github/hotamago/Islet';
export const SETTINGS_IFACE = 'io.github.hotamago.Islet1.Settings';

// Cập nhật chữ cho Adw.EntryRow / PasswordEntryRow mà không làm bật lại nút Apply (✓).
export function setEntryText(row, value) {
    const next = value ?? '';
    if (row.get_text() === next)
        return;
    const hadApply = row.get_show_apply_button();
    if (hadApply)
        row.set_show_apply_button(false);
    row.set_text(next);
    if (hadApply)
        row.set_show_apply_button(true);
}

const SettingsIface = `
<node>
  <interface name="io.github.hotamago.Islet1.Settings">
    <method name="ListAgents">
      <arg type="a(ssbs)" name="agents" direction="out"/>
    </method>
    <method name="GetAgent">
      <arg type="a{sv}" name="agent" direction="out"/>
    </method>
    <method name="AgentOptions">
      <arg type="a{sv}" name="options" direction="out"/>
    </method>
    <method name="ListSessions">
      <arg type="a(ssss)" name="sessions" direction="out"/>
    </method>
    <method name="SetAgent">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="agent" direction="out"/>
    </method>
    <signal name="AgentChanged">
      <arg type="a{sv}" name="agent"/>
    </signal>
    <method name="GetGeneral">
      <arg type="a{sv}" name="general" direction="out"/>
    </method>
    <method name="SetGeneral">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="general" direction="out"/>
    </method>
    <method name="CheckUpdate">
      <arg type="a{sv}" name="general" direction="out"/>
    </method>
    <method name="GetWake">
      <arg type="a{sv}" name="wake" direction="out"/>
    </method>
    <method name="GetAsr">
      <arg type="a{sv}" name="asr" direction="out"/>
    </method>
    <method name="SetAsr">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="asr" direction="out"/>
    </method>
    <method name="GetSpeech">
      <arg type="a{sv}" name="speech" direction="out"/>
    </method>
    <method name="SetSpeech">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="speech" direction="out"/>
    </method>
    <method name="TestSpeech">
      <arg type="s" name="text" direction="in"/>
    </method>
    <method name="CheckKeywords">
      <arg type="as" name="keywords" direction="in"/>
      <arg type="a(sbs)" name="results" direction="out"/>
    </method>
    <method name="SetWake">
      <arg type="a{sv}" name="changes" direction="in"/>
      <arg type="a{sv}" name="wake" direction="out"/>
    </method>
    <method name="StartWakeTest">
      <arg type="a{sv}" name="options" direction="in"/>
    </method>
    <method name="StopWakeTest"/>
    <method name="StartVoiceEnroll">
      <arg type="a{sv}" name="options" direction="in"/>
      <arg type="u" name="count" direction="out"/>
    </method>
    <method name="StopVoiceEnroll"/>
    <signal name="WakeTestHeard">
      <arg type="s" name="text"/>
      <arg type="s" name="tokens"/>
      <arg type="b" name="final"/>
    </signal>
    <signal name="WakeTestHit">
      <arg type="s" name="keyword"/>
      <arg type="s" name="phrase"/>
    </signal>
    <signal name="WakeTestLevel">
      <arg type="d" name="level"/>
    </signal>
    <signal name="WakeTestStopped">
      <arg type="s" name="reason"/>
    </signal>
    <signal name="WakeTestScore">
      <arg type="d" name="score"/>
      <arg type="d" name="threshold"/>
    </signal>
    <signal name="VoiceEnrollStep">
      <arg type="b" name="accepted"/>
      <arg type="u" name="count"/>
      <arg type="s" name="message"/>
    </signal>
    <signal name="VoiceEnrollDone">
      <arg type="u" name="count"/>
      <arg type="d" name="consistency"/>
    </signal>
    <signal name="VoiceEnrollStopped">
      <arg type="s" name="reason"/>
    </signal>
  </interface>
</node>`;

function unpackDict(dict) {
    const out = {};
    for (const [key, value] of Object.entries(dict ?? {}))
        out[key] = value instanceof GLib.Variant ? value.deepUnpack() : value;
    return out;
}

// deepUnpack() không mở các giá trị v trong a{sv}; mở thêm một lớp cho kết quả method.
function unpackValue(value) {
    if (value instanceof GLib.Variant)
        return value.deepUnpack();
    if (Array.isArray(value))
        return value.map(unpackValue);
    if (value && typeof value === 'object')
        return unpackDict(value);
    return value;
}

// Đổi lỗi D-Bus thành Error với câu báo lấy từ daemon, bỏ tiền tố GDBus.Error:…
function translateError(error) {
    if (!(error instanceof GLib.Error))
        return error instanceof Error ? error : new Error(String(error));
    const raw = error.message ?? '';
    const match = raw.match(/^GDBus\.Error:([^:]+):\s*([\s\S]*)$/);
    if (match) {
        const [, name, message] = match;
        if (name === 'org.freedesktop.DBus.Error.ServiceUnknown' ||
            name === 'org.freedesktop.DBus.Error.NameHasNoOwner')
            return new Error('Daemon Islet không chạy');
        return new Error(message || 'Lỗi không rõ');
    }
    if (/without an owner|not provided by any \.service files/.test(raw))
        return new Error('Daemon Islet không chạy');
    return new Error(raw || 'Lỗi không rõ');
}

// a{sv} từ một dict giá trị JS thường: chuỗi, số, bool, mảng chuỗi.
function variantDict(changes) {
    const dict = {};
    for (const [key, value] of Object.entries(changes)) {
        if (typeof value === 'boolean')
            dict[key] = GLib.Variant.new_boolean(value);
        else if (typeof value === 'number')
            dict[key] = key === 'count' ? GLib.Variant.new_uint32(value) : GLib.Variant.new_double(value);
        else if (Array.isArray(value))
            dict[key] = GLib.Variant.new_strv(value);
        else
            dict[key] = GLib.Variant.new_string(String(value));
    }
    return dict;
}

export class SettingsClient {
    constructor() {
        this._proxy = null;
        this._proxySignalId = 0;
        this._ownerSignalId = 0;
        this._handlers = new Map();
        this._owner = null;
        this._destroyed = false;
        this._ready = this._init();
        // Tránh unhandled rejection khi không có bus phiên; các lời gọi sẽ nhận lại lỗi.
        this._ready.catch(() => {});
    }

    /** Daemon đang giữ tên trên bus hay không. */
    get running() {
        return this._owner !== null;
    }

    get owner() {
        return this._owner;
    }

    /** Promise xong khi proxy đã dựng (kể cả khi daemon chưa chạy). */
    ready() {
        return this._ready;
    }

    connect(event, callback) {
        if (!this._handlers.has(event))
            this._handlers.set(event, new Set());
        this._handlers.get(event).add(callback);
        return callback;
    }

    disconnect(event, callback) {
        this._handlers.get(event)?.delete(callback);
    }

    _emit(event, ...args) {
        for (const callback of this._handlers.get(event) ?? [])
            callback(this, ...args);
    }

    async _init() {
        const proxy = await new Promise((resolve, reject) => {
            Gio.DBusProxy.new(Gio.DBus.session, Gio.DBusProxyFlags.DO_NOT_AUTO_START, null,
                DAEMON_NAME, DAEMON_PATH, SETTINGS_IFACE, null, (source, result) => {
                    try {
                        resolve(Gio.DBusProxy.new_finish(result));
                    } catch (e) {
                        reject(translateError(e));
                    }
                });
        });
        if (this._destroyed)
            return;
        this._proxy = proxy;
        this._owner = proxy.get_name_owner();
        this._ownerSignalId = proxy.connect('notify::g-name-owner', () => {
            const owner = proxy.get_name_owner();
            if (owner === this._owner)
                return;
            this._owner = owner;
            this._emit('daemon-changed', owner !== null);
        });
        this._proxySignalId = proxy.connect('g-signal', (_proxy, _sender, name, params) => {
            const args = params.deepUnpack();
            switch (name) {
            case 'AgentChanged':
                this._emit('agent-changed', unpackDict(args[0]));
                break;
            case 'WakeTestHeard':
                this._emit('wake-test-heard', args[0], args[1], args[2]);
                break;
            case 'WakeTestHit':
                this._emit('wake-test-hit', args[0], args[1]);
                break;
            case 'WakeTestLevel':
                this._emit('wake-test-level', args[0]);
                break;
            case 'WakeTestStopped':
                this._emit('wake-test-stopped', args[0]);
                break;
            case 'WakeTestScore':
                this._emit('wake-test-score', args[0], args[1]);
                break;
            case 'VoiceEnrollStep':
                this._emit('voice-enroll-step', args[0], args[1], args[2]);
                break;
            case 'VoiceEnrollDone':
                this._emit('voice-enroll-done', args[0], args[1]);
                break;
            case 'VoiceEnrollStopped':
                this._emit('voice-enroll-stopped', args[0]);
                break;
            }
        });
        this._emit('daemon-changed', this._owner !== null);
    }

    async _call(method, params) {
        await this._ready;
        if (!this._proxy)
            throw new Error('Daemon Islet không chạy');
        return new Promise((resolve, reject) => {
            this._proxy.call(method, params, Gio.DBusCallFlags.NONE, -1, null, (proxy, result) => {
                try {
                    resolve(unpackValue(proxy.call_finish(result).deepUnpack()));
                } catch (e) {
                    reject(translateError(e));
                }
            });
        });
    }

    async listAgents() {
        return this._call('ListAgents', null);
    }

    async getAgent() {
        return this._call('GetAgent', null);
    }

    async agentOptions() {
        return this._call('AgentOptions', null);
    }

    async listSessions() {
        return this._call('ListSessions', null);
    }

    async setAgent(changes) {
        return this._call('SetAgent', GLib.Variant.new_tuple([new GLib.Variant('a{sv}', variantDict(changes))]));
    }

    async getGeneral() {
        return this._call('GetGeneral', null);
    }

    async setGeneral(changes) {
        return this._call('SetGeneral', GLib.Variant.new_tuple([new GLib.Variant('a{sv}', variantDict(changes))]));
    }

    async checkUpdate() {
        return this._call('CheckUpdate', null);
    }

    async getWake() {
        return this._call('GetWake', null);
    }

    async getAsr() {
        return this._call('GetAsr', null);
    }

    async setAsr(changes) {
        return this._call('SetAsr', GLib.Variant.new_tuple([new GLib.Variant('a{sv}', variantDict(changes))]));
    }

    async getSpeech() {
        return this._call('GetSpeech', null);
    }

    async setSpeech(changes) {
        return this._call('SetSpeech', GLib.Variant.new_tuple([new GLib.Variant('a{sv}', variantDict(changes))]));
    }

    async testSpeech(text = '') {
        return this._call('TestSpeech', GLib.Variant.new_tuple([GLib.Variant.new_string(text)]));
    }

    async checkKeywords(keywords) {
        return this._call('CheckKeywords', GLib.Variant.new_tuple([GLib.Variant.new_strv(keywords)]));
    }

    async setWake(changes) {
        return this._call('SetWake', GLib.Variant.new_tuple([new GLib.Variant('a{sv}', variantDict(changes))]));
    }

    async startWakeTest(options) {
        return this._call('StartWakeTest', GLib.Variant.new_tuple([new GLib.Variant('a{sv}', variantDict(options))]));
    }

    async stopWakeTest() {
        return this._call('StopWakeTest', null);
    }

    async startVoiceEnroll(options) {
        const [count] = await this._call('StartVoiceEnroll',
            GLib.Variant.new_tuple([new GLib.Variant('a{sv}', variantDict(options))]));
        return count;
    }

    async stopVoiceEnroll() {
        return this._call('StopVoiceEnroll', null);
    }

    destroy() {
        this._destroyed = true;
        if (this._proxy) {
            if (this._proxySignalId)
                this._proxy.disconnect(this._proxySignalId);
            if (this._ownerSignalId)
                this._proxy.disconnect(this._ownerSignalId);
        }
        this._proxySignalId = 0;
        this._ownerSignalId = 0;
        this._proxy = null;
        this._owner = null;
        this._handlers.clear();
    }
}
