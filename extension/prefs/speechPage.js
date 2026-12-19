// Trang "Giọng nói" của cửa sổ cài đặt:
// - Nhận dạng giọng nói (ASR): Chỉ Offline (mặc định Zipformer VI, có thể chọn Whisper Base/Turbo)
//   hoặc Online + Offline (Groq Whisper miễn phí, ElevenLabs Scribe).
// - Giọng đọc (TTS): Online + Offline (Edge Neural mặc định, ElevenLabs, Google Translate)
//   và Offline (VieNeu-TTS v3 Turbo mặc định, Piper nhẹ cho laptop).
// Nhận SettingsClient qua tham số để test dựng được trang mà không cần lớp ExtensionPreferences.

import Adw from 'gi://Adw';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {tr} from '../lib/i18n.js';
import {setEntryText} from './client.js';

const ASR_MODES = [
    ['offline', 'asr_mode_offline'],
    ['auto', 'asr_mode_auto'],
];

const ASR_ONLINE_PROVIDERS = [
    ['groq', 'asr_prov_groq'],
    ['elevenlabs', 'asr_prov_el'],
];

const ASR_LANGUAGES = [
    ['vi', 'asr_lang_vi'],
    ['', 'asr_lang_auto'],
];

const GROQ_MODELS = [
    ['whisper-large-v3-turbo', 'whisper-large-v3-turbo (nhanh)'],
    ['whisper-large-v3', 'whisper-large-v3 (chính xác)'],
];

const ELEVEN_STT_MODELS = [
    ['scribe_v2', 'scribe_v2 (mới nhất)'],
    ['scribe_v1', 'scribe_v1'],
];

const MODES = [
    ['auto', 'tts_mode_auto'],
    ['offline', 'tts_mode_offline'],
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
    ['vieneu', 'tts_off_vieneu'],
    ['piper', 'tts_off_piper'],
];

const VIENEU_VOICES = [
    ['Trúc Ly', 'Trúc Ly (Nữ Bắc)'],
    ['Ngọc Huyền', 'Ngọc Huyền (Nữ Bắc)'],
];

export const SpeechPage = GObject.registerClass(
class SpeechPage extends Adw.PreferencesPage {
    _init(client) {
        super._init({
            title: tr('vi', 'tab_speech'),
            icon_name: 'audio-speakers-symbolic',
        });

        this._client = client;
        this._lang = 'vi';
        this._asr = null;
        this._asrModels = [];
        this._speech = null;
        this._piperModels = [];
        this._guard = false;
        this._loading = false;
        this._testRefreshId = 0;

        // ==================== NHẬN DẠNG GIỌNG NÓI (ASR) ====================
        this.asrGroup = new Adw.PreferencesGroup({
            title: tr(this._lang, 'grp_asr'),
            description: tr(this._lang, 'asr_desc'),
        });
        this.add(this.asrGroup);

        this.asrModeRow = new Adw.ComboRow({title: tr(this._lang, 'asr_mode_title')});
        this.asrModeRow.set_model(Gtk.StringList.new(ASR_MODES.map(([, k]) => tr(this._lang, k))));
        this.asrModeRow.connect('notify::selected', () => this._onAsrModeSelected());
        this.asrGroup.add(this.asrModeRow);

        this.asrOfflineModelRow = new Adw.ComboRow({
            title: tr(this._lang, 'asr_offline_model_title'),
            subtitle: tr(this._lang, 'asr_offline_model_sub'),
        });
        this.asrOfflineModelRow.connect('notify::selected', () => this._onAsrOfflineModelSelected());
        this.asrGroup.add(this.asrOfflineModelRow);

        this.asrLangRow = new Adw.ComboRow({title: tr(this._lang, 'asr_lang_title')});
        this.asrLangRow.set_model(Gtk.StringList.new(ASR_LANGUAGES.map(([, k]) => tr(this._lang, k))));
        this.asrLangRow.connect('notify::selected', () => this._onAsrLangSelected());
        this.asrGroup.add(this.asrLangRow);

        this.asrOnlineGroup = new Adw.PreferencesGroup({
            title: tr(this._lang, 'grp_asr_online'),
            description: tr(this._lang, 'asr_online_desc'),
        });
        this.add(this.asrOnlineGroup);

        this.asrOnlineProviderRow = new Adw.ComboRow({title: tr(this._lang, 'asr_provider_title')});
        this.asrOnlineProviderRow.set_model(Gtk.StringList.new(ASR_ONLINE_PROVIDERS.map(([, k]) => tr(this._lang, k))));
        this.asrOnlineProviderRow.connect('notify::selected', () => this._onAsrProviderSelected());
        this.asrOnlineGroup.add(this.asrOnlineProviderRow);

        this.groqKeyRow = new Adw.PasswordEntryRow({title: 'API key Groq', visible: false});
        this.groqKeyRow.set_show_apply_button(true);
        this.groqKeyRow.connect('apply', () => this._onGroqKeyApply());
        this.asrOnlineGroup.add(this.groqKeyRow);

        this.groqKeyStatusRow = new Adw.ActionRow({
            title: 'Trạng thái API key Groq',
            subtitle: 'Chưa nhập',
            visible: false,
        });
        this.groqClearKeyButton = new Gtk.Button({label: 'Xoá key', valign: Gtk.Align.CENTER});
        this.groqClearKeyButton.add_css_class('destructive-action');
        this.groqClearKeyButton.connect('clicked', () => this._onGroqClearKey());
        this.groqKeyStatusRow.add_suffix(this.groqClearKeyButton);
        this.asrOnlineGroup.add(this.groqKeyStatusRow);

        this.groqModelRow = new Adw.ComboRow({title: 'Model Groq', visible: false});
        this.groqModelRow.set_model(Gtk.StringList.new(GROQ_MODELS.map(([, label]) => label)));
        this.groqModelRow.connect('notify::selected', () => this._onGroqModelSelected());
        this.asrOnlineGroup.add(this.groqModelRow);

        this.elevenSttModelRow = new Adw.ComboRow({title: 'Model ElevenLabs STT', visible: false});
        this.elevenSttModelRow.set_model(Gtk.StringList.new(ELEVEN_STT_MODELS.map(([, label]) => label)));
        this.elevenSttModelRow.connect('notify::selected', () => this._onElevenSttModelSelected());
        this.asrOnlineGroup.add(this.elevenSttModelRow);

        this.elevenSttKeyRow = new Adw.ActionRow({
            title: 'Dùng chung API key ElevenLabs',
            subtitle: 'Chưa nhập API key ElevenLabs',
            visible: false,
        });
        this.asrOnlineGroup.add(this.elevenSttKeyRow);

        this.asrErrorRow = new Adw.ActionRow({
            title: 'Nhận dạng Online vừa lỗi (đang dự phòng Offline)',
            visible: false,
        });
        this.asrErrorRow.add_prefix(new Gtk.Image({
            icon_name: 'dialog-warning-symbolic',
            valign: Gtk.Align.CENTER,
        }));
        this.asrOnlineGroup.add(this.asrErrorRow);

        // ==================== GIỌNG ĐỌC (TTS) ====================
        this.modeGroup = new Adw.PreferencesGroup({
            title: tr(this._lang, 'grp_tts'),
            description: tr(this._lang, 'tts_desc'),
        });
        this.add(this.modeGroup);

        this.ttsEnabledRow = new Adw.SwitchRow({
            title: tr(this._lang, 'tts_enabled_title'),
            subtitle: tr(this._lang, 'tts_enabled_sub'),
            active: true,
        });
        this.ttsEnabledRow.connect('notify::active', () => this._onTtsEnabledToggled());
        this.modeGroup.add(this.ttsEnabledRow);

        this.modeRow = new Adw.ComboRow({title: tr(this._lang, 'tts_mode_title')});
        this.modeRow.set_model(Gtk.StringList.new(MODES.map(([, k]) => tr(this._lang, k))));
        this.modeRow.connect('notify::selected', () => this._onModeSelected());
        this.modeGroup.add(this.modeRow);

        this.testRow = new Adw.ActionRow({
            title: tr(this._lang, 'tts_test_title'),
            subtitle: tr(this._lang, 'tts_test_sub'),
        });
        this.testButton = new Gtk.Button({label: tr(this._lang, 'btn_test'), valign: Gtk.Align.CENTER});
        this.testButton.add_css_class('suggested-action');
        this.testButton.connect('clicked', () => this._onTest());
        this.testRow.add_suffix(this.testButton);
        this.modeGroup.add(this.testRow);

        // --- Nhóm Online ---
        this.onlineGroup = new Adw.PreferencesGroup({title: tr(this._lang, 'grp_tts_online')});
        this.add(this.onlineGroup);

        this.onlineProviderRow = new Adw.ComboRow({title: tr(this._lang, 'tts_online_prov_title')});
        this.onlineProviderRow.set_model(Gtk.StringList.new(ONLINE_PROVIDERS.map(([, label]) => label)));
        this.onlineProviderRow.connect('notify::selected', () => this._onOnlineProviderSelected());
        this.onlineGroup.add(this.onlineProviderRow);

        this.edgeVoiceRow = new Adw.ComboRow({title: tr(this._lang, 'edge_voice_title')});
        this.edgeVoiceRow.set_model(Gtk.StringList.new(EDGE_VOICES.map(([, label]) => label)));
        this.edgeVoiceRow.connect('notify::selected', () => this._onEdgeVoiceSelected());
        this.onlineGroup.add(this.edgeVoiceRow);

        this.edgeStatusRow = new Adw.ActionRow({
            title: tr(this._lang, 'edge_status_title'),
            subtitle: tr(this._lang, 'edge_status_sub'),
            visible: false,
        });
        this.onlineGroup.add(this.edgeStatusRow);

        this.elevenKeyRow = new Adw.PasswordEntryRow({title: tr(this._lang, 'el_key_title'), visible: false});
        this.elevenKeyRow.set_show_apply_button(true);
        this.elevenKeyRow.connect('apply', () => this._onElevenKeyApply());
        this.onlineGroup.add(this.elevenKeyRow);

        this.elevenKeyStatusRow = new Adw.ActionRow({
            title: tr(this._lang, 'el_key_status_title'),
            subtitle: tr(this._lang, 'el_key_empty'),
            visible: false,
        });
        this.elevenClearKeyButton = new Gtk.Button({label: tr(this._lang, 'btn_clear_key'), valign: Gtk.Align.CENTER});
        this.elevenClearKeyButton.add_css_class('destructive-action');
        this.elevenClearKeyButton.connect('clicked', () => this._onElevenClearKey());
        this.elevenKeyStatusRow.add_suffix(this.elevenClearKeyButton);
        this.onlineGroup.add(this.elevenKeyStatusRow);

        this.elevenModelRow = new Adw.EntryRow({title: tr(this._lang, 'el_model_title'), visible: false});
        this.elevenModelRow.set_show_apply_button(true);
        this.elevenModelRow.connect('apply', () => this._onElevenModelApply());
        this.onlineGroup.add(this.elevenModelRow);

        this.elevenVoiceRow = new Adw.EntryRow({title: tr(this._lang, 'el_voice_title'), visible: false});
        this.elevenVoiceRow.set_show_apply_button(true);
        this.elevenVoiceRow.connect('apply', () => this._onElevenVoiceApply());
        this.onlineGroup.add(this.elevenVoiceRow);

        this.elevenHintRow = new Adw.ActionRow({
            title: tr(this._lang, 'el_hint_title'),
            subtitle: tr(this._lang, 'el_hint_sub'),
            visible: false,
        });
        this.onlineGroup.add(this.elevenHintRow);

        this.onlineErrorRow = new Adw.ActionRow({
            title: tr(this._lang, 'tts_err_title'),
            visible: false,
        });
        this.onlineErrorRow.add_prefix(new Gtk.Image({
            icon_name: 'dialog-warning-symbolic',
            valign: Gtk.Align.CENTER,
        }));
        this.onlineGroup.add(this.onlineErrorRow);

        // --- Nhóm Offline ---
        this.offlineGroup = new Adw.PreferencesGroup({title: tr(this._lang, 'grp_tts_offline')});
        this.add(this.offlineGroup);

        this.offlineProviderRow = new Adw.ComboRow({title: tr(this._lang, 'tts_off_prov_title')});
        this.offlineProviderRow.set_model(Gtk.StringList.new(OFFLINE_PROVIDERS.map(([, k]) => tr(this._lang, k))));
        this.offlineProviderRow.connect('notify::selected', () => this._onOfflineProviderSelected());
        this.offlineGroup.add(this.offlineProviderRow);

        this.vieneuVoiceRow = new Adw.ComboRow({title: tr(this._lang, 'vieneu_voice_title')});
        this.vieneuVoiceRow.set_model(Gtk.StringList.new(VIENEU_VOICES.map(([, label]) => label)));
        this.vieneuVoiceRow.connect('notify::selected', () => this._onVieneuVoiceSelected());
        this.offlineGroup.add(this.vieneuVoiceRow);

        this.vieneuStatusRow = new Adw.ActionRow({
            title: tr(this._lang, 'vieneu_status_title'),
            subtitle: tr(this._lang, 'vieneu_status_sub'),
            visible: false,
        });
        this.offlineGroup.add(this.vieneuStatusRow);

        this.piperModelRow = new Adw.ComboRow({title: tr(this._lang, 'piper_model_title'), visible: false});
        this.piperModelRow.connect('notify::selected', () => this._onPiperModelSelected());
        this.offlineGroup.add(this.piperModelRow);

        this._client.connect('daemon-changed', (_client, running) => this._onDaemonChanged(running));
        this.connect('destroy', () => this._clearTestRefresh());
        this._reload();
    }

    setLanguage(lang) {
        this._lang = lang === 'en' ? 'en' : 'vi';
        this._guard = true;
        this.title = tr(this._lang, 'tab_speech');

        this.asrGroup.title = tr(this._lang, 'grp_asr');
        this.asrGroup.description = tr(this._lang, 'asr_desc');
        this.asrModeRow.title = tr(this._lang, 'asr_mode_title');
        const asrModeSel = this.asrModeRow.get_selected();
        this.asrModeRow.set_model(Gtk.StringList.new(ASR_MODES.map(([, k]) => tr(this._lang, k))));
        this.asrModeRow.set_selected(asrModeSel);
        this.asrOfflineModelRow.title = tr(this._lang, 'asr_offline_model_title');
        this.asrOfflineModelRow.subtitle = tr(this._lang, 'asr_offline_model_sub');
        this.asrLangRow.title = tr(this._lang, 'asr_lang_title');
        const asrLangSel = this.asrLangRow.get_selected();
        this.asrLangRow.set_model(Gtk.StringList.new(ASR_LANGUAGES.map(([, k]) => tr(this._lang, k))));
        this.asrLangRow.set_selected(asrLangSel);

        this.asrOnlineGroup.title = tr(this._lang, 'grp_asr_online');
        this.asrOnlineGroup.description = tr(this._lang, 'asr_online_desc');
        this.asrOnlineProviderRow.title = tr(this._lang, 'asr_provider_title');
        const asrProvSel = this.asrOnlineProviderRow.get_selected();
        this.asrOnlineProviderRow.set_model(Gtk.StringList.new(ASR_ONLINE_PROVIDERS.map(([, k]) => tr(this._lang, k))));
        this.asrOnlineProviderRow.set_selected(asrProvSel);
        this.groqKeyRow.title = tr(this._lang, 'groq_key_title');
        this.groqKeyStatusRow.title = tr(this._lang, 'groq_status_title');
        this.groqClearKeyButton.label = tr(this._lang, 'btn_clear_key');
        this.groqModelRow.title = tr(this._lang, 'groq_model_title');
        this.elevenSttModelRow.title = tr(this._lang, 'el_stt_model_title');
        this.elevenSttKeyRow.title = tr(this._lang, 'el_stt_key_title');
        this.asrErrorRow.title = tr(this._lang, 'asr_err_title');

        this.modeGroup.title = tr(this._lang, 'grp_tts');
        this.modeGroup.description = tr(this._lang, 'tts_desc');
        this.ttsEnabledRow.title = tr(this._lang, 'tts_enabled_title');
        this.ttsEnabledRow.subtitle = tr(this._lang, 'tts_enabled_sub');
        this.modeRow.title = tr(this._lang, 'tts_mode_title');
        const modeSel = this.modeRow.get_selected();
        this.modeRow.set_model(Gtk.StringList.new(MODES.map(([, k]) => tr(this._lang, k))));
        this.modeRow.set_selected(modeSel);
        this.testRow.title = tr(this._lang, 'tts_test_title');
        this.testRow.subtitle = tr(this._lang, 'tts_test_sub');
        this.testButton.label = tr(this._lang, 'btn_test');

        this.onlineGroup.title = tr(this._lang, 'grp_tts_online');
        this.onlineProviderRow.title = tr(this._lang, 'tts_online_prov_title');
        this.edgeVoiceRow.title = tr(this._lang, 'edge_voice_title');
        this.edgeStatusRow.title = tr(this._lang, 'edge_status_title');
        this.edgeStatusRow.subtitle = tr(this._lang, 'edge_status_sub');
        this.elevenKeyRow.title = tr(this._lang, 'el_key_title');
        this.elevenKeyStatusRow.title = tr(this._lang, 'el_key_status_title');
        this.elevenClearKeyButton.label = tr(this._lang, 'btn_clear_key');
        this.elevenModelRow.title = tr(this._lang, 'el_model_title');
        this.elevenVoiceRow.title = tr(this._lang, 'el_voice_title');
        this.elevenHintRow.title = tr(this._lang, 'el_hint_title');
        this.elevenHintRow.subtitle = tr(this._lang, 'el_hint_sub');
        this.onlineErrorRow.title = tr(this._lang, 'tts_err_title');

        this.offlineGroup.title = tr(this._lang, 'grp_tts_offline');
        this.offlineProviderRow.title = tr(this._lang, 'tts_off_prov_title');
        const offSel = this.offlineProviderRow.get_selected();
        this.offlineProviderRow.set_model(Gtk.StringList.new(OFFLINE_PROVIDERS.map(([, k]) => tr(this._lang, k))));
        this.offlineProviderRow.set_selected(offSel);
        this.vieneuVoiceRow.title = tr(this._lang, 'vieneu_voice_title');
        this.vieneuStatusRow.title = tr(this._lang, 'vieneu_status_title');
        this.vieneuStatusRow.subtitle = tr(this._lang, 'vieneu_status_sub');
        this.piperModelRow.title = tr(this._lang, 'piper_model_title');

        this._guard = false;
        if (this._asr)
            this._applyAsr(this._asr);
        if (this._speech)
            this._applySpeech(this._speech);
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
        for (const group of [this.asrGroup, this.asrOnlineGroup, this.modeGroup, this.onlineGroup, this.offlineGroup])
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
            const [[asr], [speech]] = await Promise.all([
                this._client.getAsr(),
                this._client.getSpeech(),
            ]);
            this._applyAsr(asr);
            this._applySpeech(speech);
        } catch (e) {
            this._toast(e.message);
        } finally {
            this._loading = false;
        }
    }

    _applyAsr(asr) {
        this._asr = asr;
        this._guard = true;

        const modeIdx = ASR_MODES.findIndex(([v]) => v === asr.mode);
        this.asrModeRow.set_selected(modeIdx >= 0 ? modeIdx : 0);
        this.asrOnlineGroup.sensitive = this._client.running && asr.mode !== 'offline';

        this._asrModels = asr.offline_models?.length
            ? [...asr.offline_models]
            : [asr.offline_model || 'asr-vi-int8-2025-04-20'];
        this.asrOfflineModelRow.set_model(Gtk.StringList.new(this._asrModels));
        const modelIdx = this._asrModels.indexOf(asr.offline_model);
        this.asrOfflineModelRow.set_selected(modelIdx >= 0 ? modelIdx : 0);

        const langIdx = ASR_LANGUAGES.findIndex(([v]) => v === (asr.language ?? 'vi'));
        this.asrLangRow.set_selected(langIdx >= 0 ? langIdx : 0);

        const provIdx = ASR_ONLINE_PROVIDERS.findIndex(([v]) => v === asr.online_provider);
        this.asrOnlineProviderRow.set_selected(provIdx >= 0 ? provIdx : 0);

        const isGroq = asr.online_provider === 'groq';
        const isEl = asr.online_provider === 'elevenlabs';
        this.groqKeyRow.visible = isGroq;
        this.groqKeyStatusRow.visible = isGroq;
        this.groqKeyStatusRow.subtitle = asr.groq_has_key
            ? tr(this._lang, 'groq_status_saved')
            : tr(this._lang, 'groq_status_empty');
        this.groqClearKeyButton.visible = !!asr.groq_has_key;
        this.groqModelRow.visible = isGroq;
        const groqIdx = GROQ_MODELS.findIndex(([v]) => v === asr.groq_model);
        this.groqModelRow.set_selected(groqIdx >= 0 ? groqIdx : 0);

        this.elevenSttModelRow.visible = isEl;
        const elIdx = ELEVEN_STT_MODELS.findIndex(([v]) => v === asr.elevenlabs_model);
        this.elevenSttModelRow.set_selected(elIdx >= 0 ? elIdx : 0);
        this.elevenSttKeyRow.visible = isEl;
        this.elevenSttKeyRow.subtitle = asr.elevenlabs_has_key
            ? tr(this._lang, 'el_stt_key_saved')
            : tr(this._lang, 'el_stt_key_empty');

        const asrErr = (asr.online_error ?? '').trim();
        this.asrErrorRow.visible = asr.mode !== 'offline' && !!asrErr;
        this.asrErrorRow.subtitle = asrErr;

        this._guard = false;
    }

    async _setAsr(changes) {
        try {
            const [asr] = await this._client.setAsr(changes);
            this._applyAsr(asr);
        } catch (e) {
            this._toast(e.message);
            if (this._asr)
                this._applyAsr(this._asr);
        }
    }

    async _onAsrModeSelected() {
        if (this._guard)
            return;
        const entry = ASR_MODES[this.asrModeRow.get_selected()];
        if (!entry || entry[0] === this._asr?.mode)
            return;
        await this._setAsr({mode: entry[0]});
    }

    async _onAsrOfflineModelSelected() {
        if (this._guard)
            return;
        const model = this._asrModels[this.asrOfflineModelRow.get_selected()];
        if (!model || model === this._asr?.offline_model)
            return;
        await this._setAsr({offline_model: model});
    }

    async _onAsrLangSelected() {
        if (this._guard)
            return;
        const entry = ASR_LANGUAGES[this.asrLangRow.get_selected()];
        if (!entry || entry[0] === (this._asr?.language ?? 'vi'))
            return;
        await this._setAsr({language: entry[0]});
    }

    async _onAsrProviderSelected() {
        if (this._guard)
            return;
        const entry = ASR_ONLINE_PROVIDERS[this.asrOnlineProviderRow.get_selected()];
        if (!entry || entry[0] === this._asr?.online_provider)
            return;
        await this._setAsr({online_provider: entry[0]});
    }

    async _onGroqKeyApply() {
        const key = this.groqKeyRow.get_text().trim();
        if (!key)
            return;
        await this._setAsr({groq_api_key: key});
        setEntryText(this.groqKeyRow, '');
        this._toast(tr(this._lang, 'toast_groq_saved'));
    }

    async _onGroqClearKey() {
        await this._setAsr({groq_clear_key: true});
        this._toast(tr(this._lang, 'toast_groq_cleared'));
    }

    async _onGroqModelSelected() {
        if (this._guard)
            return;
        const entry = GROQ_MODELS[this.groqModelRow.get_selected()];
        if (!entry || entry[0] === this._asr?.groq_model)
            return;
        await this._setAsr({groq_model: entry[0]});
    }

    async _onElevenSttModelSelected() {
        if (this._guard)
            return;
        const entry = ELEVEN_STT_MODELS[this.elevenSttModelRow.get_selected()];
        if (!entry || entry[0] === this._asr?.elevenlabs_model)
            return;
        await this._setAsr({elevenlabs_model: entry[0]});
    }

    _applySpeech(speech) {
        this._speech = speech;
        this._guard = true;

        const enabled = speech.enabled !== undefined ? !!speech.enabled : true;
        this.ttsEnabledRow.set_active(enabled);
        this.modeRow.sensitive = enabled;
        this.testRow.sensitive = enabled;
        this.offlineGroup.sensitive = this._client.running && enabled;

        const modeIdx = MODES.findIndex(([v]) => v === speech.mode);
        this.modeRow.set_selected(modeIdx >= 0 ? modeIdx : 0);
        this.onlineGroup.sensitive = this._client.running && enabled && speech.mode !== 'offline';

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
            ? tr(this._lang, 'el_key_saved')
            : tr(this._lang, 'el_key_empty');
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

    async _onTtsEnabledToggled() {
        if (this._guard)
            return;
        const active = this.ttsEnabledRow.get_active();
        if (this._speech && active === (this._speech.enabled !== false))
            return;
        await this._setSpeech({enabled: active});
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
        this._toast(tr(this._lang, 'toast_el_saved'));
        // Đồng bộ trạng thái dùng chung key với nhóm ElevenLabs Scribe.
        this._reload();
    }

    async _onElevenClearKey() {
        await this._setSpeech({elevenlabs_clear_key: true});
        this._toast(tr(this._lang, 'toast_el_cleared'));
        this._reload();
    }

    async _onElevenModelApply() {
        const model = this.elevenModelRow.get_text().trim();
        if (model === (this._speech?.elevenlabs_model ?? ''))
            return;
        await this._setSpeech({elevenlabs_model: model});
        this._toast(tr(this._lang, 'toast_el_model_saved'));
    }

    async _onElevenVoiceApply() {
        const voice = this.elevenVoiceRow.get_text().trim();
        if (voice === (this._speech?.elevenlabs_voice ?? ''))
            return;
        await this._setSpeech({elevenlabs_voice: voice});
        this._toast(tr(this._lang, 'toast_el_voice_saved'));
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
