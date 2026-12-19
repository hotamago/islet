// Trang "Giọng đọc" của cửa sổ cài đặt: chọn chế độ (Online dự phòng Offline / Chỉ Offline),
// nhà cung cấp online (Edge Neural, ElevenLabs, Google Translate) và offline (VieNeu-TTS, Piper).
// Nhận SettingsClient qua tham số để test dựng được trang mà không cần lớp ExtensionPreferences.

import Adw from 'gi://Adw';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {setEntryText} from './client.js';

const MODES = [
    ['auto', 'Online + Offline'],
    ['offline', 'Chỉ Offline'],
];

const ONLINE_PROVIDERS = [
    ['edge', 'Microsoft Edge Neural'],
    ['elevenlabs', 'ElevenLabs'],
    ['google', 'Google Translate'],
];

const EDGE_VOICES = [
    ['vi-VN-HoaiMyNeural', 'Hoài My (Nữ)'],
    ['vi-VN-NamMinhNeural', 'Nam Minh (Nam)'],
];

const OFFLINE_PROVIDERS = [
    ['vieneu', 'VieNeu-TTS v3 Turbo'],
    ['piper', 'Piper (nhẹ cho laptop)'],
];

const VIENEU_VOICES = [
    ['Trúc Ly', 'Trúc Ly (Nữ Bắc)'],
    ['Ngọc Huyền', 'Ngọc Huyền (Nữ Bắc)'],
];

export const SpeechPage = GObject.registerClass(
class SpeechPage extends Adw.PreferencesPage {
    _init(client) {
        super._init({
            title: 'Giọng đọc',
            icon_name: 'audio-speakers-symbolic',
        });

        this._client = client;
        this._speech = null;
        this._piperModels = [];
        this._guard = false;
        this._loading = false;
        this._testRefreshId = 0;

        // --- Nhóm Chế độ ---
        this.modeGroup = new Adw.PreferencesGroup({
            title: 'Chế độ',
            description: 'Tự động rơi về giọng Offline khi mất mạng, lỗi kết nối hoặc hết quota.',
        });
        this.add(this.modeGroup);

        this.modeRow = new Adw.ComboRow({title: 'Nguồn giọng đọc'});
        this.modeRow.set_model(Gtk.StringList.new(MODES.map(([, label]) => label)));
        this.modeRow.connect('notify::selected', () => this._onModeSelected());
        this.modeGroup.add(this.modeRow);

        this.testRow = new Adw.ActionRow({
            title: 'Nghe thử giọng hiện tại',
            subtitle: 'Đọc một câu ngắn bằng cấu hình đang chọn',
        });
        this.testButton = new Gtk.Button({label: 'Nghe thử', valign: Gtk.Align.CENTER});
        this.testButton.add_css_class('suggested-action');
        this.testButton.connect('clicked', () => this._onTest());
        this.testRow.add_suffix(this.testButton);
        this.modeGroup.add(this.testRow);

        // --- Nhóm Online ---
        this.onlineGroup = new Adw.PreferencesGroup({title: 'Giọng đọc Online'});
        this.add(this.onlineGroup);

        this.onlineProviderRow = new Adw.ComboRow({title: 'Nhà cung cấp Online'});
        this.onlineProviderRow.set_model(Gtk.StringList.new(ONLINE_PROVIDERS.map(([, label]) => label)));
        this.onlineProviderRow.connect('notify::selected', () => this._onOnlineProviderSelected());
        this.onlineGroup.add(this.onlineProviderRow);

        this.edgeVoiceRow = new Adw.ComboRow({title: 'Giọng Edge Neural'});
        this.edgeVoiceRow.set_model(Gtk.StringList.new(EDGE_VOICES.map(([, label]) => label)));
        this.edgeVoiceRow.connect('notify::selected', () => this._onEdgeVoiceSelected());
        this.onlineGroup.add(this.edgeVoiceRow);

        this.edgeStatusRow = new Adw.ActionRow({
            title: 'Chưa cài môi trường Edge Neural',
            subtitle: 'Chạy scripts/setup-tts.sh để kích hoạt',
            visible: false,
        });
        this.onlineGroup.add(this.edgeStatusRow);

        this.elevenKeyRow = new Adw.PasswordEntryRow({title: 'API key ElevenLabs', visible: false});
        this.elevenKeyRow.set_show_apply_button(true);
        this.elevenKeyRow.connect('apply', () => this._onElevenKeyApply());
        this.onlineGroup.add(this.elevenKeyRow);

        this.elevenKeyStatusRow = new Adw.ActionRow({
            title: 'Trạng thái API key',
            subtitle: 'Chưa nhập',
            visible: false,
        });
        this.elevenClearKeyButton = new Gtk.Button({label: 'Xoá key', valign: Gtk.Align.CENTER});
        this.elevenClearKeyButton.add_css_class('destructive-action');
        this.elevenClearKeyButton.connect('clicked', () => this._onElevenClearKey());
        this.elevenKeyStatusRow.add_suffix(this.elevenClearKeyButton);
        this.onlineGroup.add(this.elevenKeyStatusRow);

        this.elevenModelRow = new Adw.EntryRow({title: 'Model ElevenLabs', visible: false});
        this.elevenModelRow.set_show_apply_button(true);
        this.elevenModelRow.connect('apply', () => this._onElevenModelApply());
        this.onlineGroup.add(this.elevenModelRow);

        this.elevenVoiceRow = new Adw.EntryRow({title: 'Voice ID ElevenLabs', visible: false});
        this.elevenVoiceRow.set_show_apply_button(true);
        this.elevenVoiceRow.connect('apply', () => this._onElevenVoiceApply());
        this.onlineGroup.add(this.elevenVoiceRow);

        this.elevenHintRow = new Adw.ActionRow({
            title: 'Lưu ý gói miễn phí ElevenLabs',
            subtitle: 'API miễn phí chỉ dùng được giọng mặc định (vd. Sarah EXAVITQu4vr4xnSDxMaL, Lily pFZP5JQG7iQjIQuC4Bku, George JBFqnCBsd6RMkjVDRZzb), không dùng được giọng Voice Library.',
            visible: false,
        });
        this.onlineGroup.add(this.elevenHintRow);

        this.onlineErrorRow = new Adw.ActionRow({
            title: 'Giọng Online vừa lỗi (đang dự phòng Offline)',
            visible: false,
        });
        this.onlineErrorRow.add_prefix(new Gtk.Image({
            icon_name: 'dialog-warning-symbolic',
            valign: Gtk.Align.CENTER,
        }));
        this.onlineGroup.add(this.onlineErrorRow);

        // --- Nhóm Offline ---
        this.offlineGroup = new Adw.PreferencesGroup({title: 'Giọng đọc Offline'});
        this.add(this.offlineGroup);

        this.offlineProviderRow = new Adw.ComboRow({title: 'Nhà cung cấp Offline'});
        this.offlineProviderRow.set_model(Gtk.StringList.new(OFFLINE_PROVIDERS.map(([, label]) => label)));
        this.offlineProviderRow.connect('notify::selected', () => this._onOfflineProviderSelected());
        this.offlineGroup.add(this.offlineProviderRow);

        this.vieneuVoiceRow = new Adw.ComboRow({title: 'Giọng VieNeu-TTS'});
        this.vieneuVoiceRow.set_model(Gtk.StringList.new(VIENEU_VOICES.map(([, label]) => label)));
        this.vieneuVoiceRow.connect('notify::selected', () => this._onVieneuVoiceSelected());
        this.offlineGroup.add(this.vieneuVoiceRow);

        this.vieneuStatusRow = new Adw.ActionRow({
            title: 'Chưa cài môi trường VieNeu-TTS',
            subtitle: 'Chạy scripts/setup-tts.sh để kích hoạt; tạm dự phòng Piper',
            visible: false,
        });
        this.offlineGroup.add(this.vieneuStatusRow);

        this.piperModelRow = new Adw.ComboRow({title: 'Model Piper', visible: false});
        this.piperModelRow.connect('notify::selected', () => this._onPiperModelSelected());
        this.offlineGroup.add(this.piperModelRow);

        this._client.connect('daemon-changed', (_client, running) => this._onDaemonChanged(running));
        this.connect('destroy', () => this._clearTestRefresh());
        this._reload();
    }

    _clearTestRefresh() {
        if (this._testRefreshId) {
            GLib.source_remove(this._testRefreshId);
            this._testRefreshId = 0;
        }
    }

    _toast(message) {
        const root = this.get_root();
        if (root && typeof root.add_toast === 'function')
            root.add_toast(new Adw.Toast({title: message, timeout: 2}));
        else
            console.warn(`Islet prefs: ${message}`);
    }

    _updateDaemonUi(running) {
        for (const group of [this.modeGroup, this.onlineGroup, this.offlineGroup])
            group.sensitive = running;
    }

    _onDaemonChanged(running) {
        this._updateDaemonUi(running);
        if (running)
            this._reload();
    }

    async _reload() {
        if (this._loading)
            return;
        this._loading = true;
        try {
            await this._client.ready();
            this._updateDaemonUi(this._client.running);
            if (!this._client.running)
                return;
            const [speech] = await this._client.getSpeech();
            this._applySpeech(speech);
        } catch (e) {
            this._toast(e.message);
        } finally {
            this._loading = false;
        }
    }

    _applySpeech(speech) {
        this._speech = speech;
        this._guard = true;

        const modeIdx = MODES.findIndex(([v]) => v === speech.mode);
        this.modeRow.set_selected(modeIdx >= 0 ? modeIdx : 0);
        this.onlineGroup.sensitive = this._client.running && speech.mode !== 'offline';

        const onlineIdx = ONLINE_PROVIDERS.findIndex(([v]) => v === speech.online_provider);
        this.onlineProviderRow.set_selected(onlineIdx >= 0 ? onlineIdx : 0);

        const edgeIdx = EDGE_VOICES.findIndex(([v]) => v === speech.edge_voice);
        this.edgeVoiceRow.set_selected(edgeIdx >= 0 ? edgeIdx : 0);

        const isEdge = speech.online_provider === 'edge';
        const isEleven = speech.online_provider === 'elevenlabs';
        this.edgeVoiceRow.visible = isEdge;
        this.edgeStatusRow.visible = isEdge && !speech.edge_ready;
        this.elevenKeyRow.visible = isEleven;
        this.elevenKeyStatusRow.visible = isEleven;
        this.elevenKeyStatusRow.subtitle = speech.elevenlabs_has_key
            ? 'Đã lưu trong ~/.config/agent-secrets/elevenlabs.apikey'
            : 'Chưa nhập (nhập ở trên rồi bấm Áp dụng)';
        this.elevenClearKeyButton.visible = !!speech.elevenlabs_has_key;
        this.elevenModelRow.visible = isEleven;
        this.elevenVoiceRow.visible = isEleven;
        this.elevenHintRow.visible = isEleven;
        setEntryText(this.elevenModelRow, speech.elevenlabs_model ?? '');
        setEntryText(this.elevenVoiceRow, speech.elevenlabs_voice ?? '');

        const onlineErr = (speech.online_error ?? '').trim();
        this.onlineErrorRow.visible = speech.mode !== 'offline' && !!onlineErr;
        this.onlineErrorRow.subtitle = onlineErr;

        const offIdx = OFFLINE_PROVIDERS.findIndex(([v]) => v === speech.offline_provider);
        this.offlineProviderRow.set_selected(offIdx >= 0 ? offIdx : 0);

        const vieneuIdx = VIENEU_VOICES.findIndex(([v]) => v === speech.vieneu_voice);
        this.vieneuVoiceRow.set_selected(vieneuIdx >= 0 ? vieneuIdx : 0);

        const isVieneu = speech.offline_provider === 'vieneu';
        const isPiper = speech.offline_provider === 'piper';
        this.vieneuVoiceRow.visible = isVieneu;
        this.vieneuStatusRow.visible = isVieneu && !speech.vieneu_ready;

        this._piperModels = speech.piper_models?.length ? [...speech.piper_models] : [speech.piper_model || 'tts-vi-vais1000'];
        this.piperModelRow.set_model(Gtk.StringList.new(this._piperModels));
        const piperIdx = this._piperModels.indexOf(speech.piper_model);
        this.piperModelRow.set_selected(piperIdx >= 0 ? piperIdx : 0);
        this.piperModelRow.visible = isPiper;

        this._guard = false;
    }

    async _setSpeech(changes) {
        try {
            const [speech] = await this._client.setSpeech(changes);
            this._applySpeech(speech);
        } catch (e) {
            this._toast(e.message);
            if (this._speech)
                this._applySpeech(this._speech);
        }
    }

    async _onModeSelected() {
        if (this._guard)
            return;
        const entry = MODES[this.modeRow.get_selected()];
        if (!entry || entry[0] === this._speech?.mode)
            return;
        await this._setSpeech({mode: entry[0]});
    }

    async _onOnlineProviderSelected() {
        if (this._guard)
            return;
        const entry = ONLINE_PROVIDERS[this.onlineProviderRow.get_selected()];
        if (!entry || entry[0] === this._speech?.online_provider)
            return;
        await this._setSpeech({online_provider: entry[0]});
    }

    async _onEdgeVoiceSelected() {
        if (this._guard)
            return;
        const entry = EDGE_VOICES[this.edgeVoiceRow.get_selected()];
        if (!entry || entry[0] === this._speech?.edge_voice)
            return;
        await this._setSpeech({edge_voice: entry[0]});
    }

    async _onElevenKeyApply() {
        const key = this.elevenKeyRow.get_text().trim();
        if (!key)
            return;
        await this._setSpeech({elevenlabs_api_key: key});
        setEntryText(this.elevenKeyRow, '');
        this._toast('Đã lưu API key ElevenLabs');
    }

    async _onElevenClearKey() {
        await this._setSpeech({elevenlabs_clear_key: true});
        this._toast('Đã xoá API key ElevenLabs');
    }

    async _onElevenModelApply() {
        const model = this.elevenModelRow.get_text().trim();
        if (model === (this._speech?.elevenlabs_model ?? ''))
            return;
        await this._setSpeech({elevenlabs_model: model});
        this._toast('Đã lưu Model ElevenLabs');
    }

    async _onElevenVoiceApply() {
        const voice = this.elevenVoiceRow.get_text().trim();
        if (voice === (this._speech?.elevenlabs_voice ?? ''))
            return;
        await this._setSpeech({elevenlabs_voice: voice});
        this._toast('Đã lưu Voice ID ElevenLabs');
    }

    async _onOfflineProviderSelected() {
        if (this._guard)
            return;
        const entry = OFFLINE_PROVIDERS[this.offlineProviderRow.get_selected()];
        if (!entry || entry[0] === this._speech?.offline_provider)
            return;
        await this._setSpeech({offline_provider: entry[0]});
    }

    async _onVieneuVoiceSelected() {
        if (this._guard)
            return;
        const entry = VIENEU_VOICES[this.vieneuVoiceRow.get_selected()];
        if (!entry || entry[0] === this._speech?.vieneu_voice)
            return;
        await this._setSpeech({vieneu_voice: entry[0]});
    }

    async _onPiperModelSelected() {
        if (this._guard)
            return;
        const model = this._piperModels[this.piperModelRow.get_selected()];
        if (!model || model === this._speech?.piper_model)
            return;
        await this._setSpeech({piper_model: model});
    }

    async _onTest() {
        this._clearTestRefresh();
        try {
            await this._client.testSpeech('');
            this._testRefreshId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 2500, () => {
                this._testRefreshId = 0;
                this._reload();
                return GLib.SOURCE_REMOVE;
            });
        } catch (e) {
            this._toast(e.message);
        }
    }
});
