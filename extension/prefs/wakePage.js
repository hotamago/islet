// Trang "Từ đánh thức" của cửa sổ cài đặt: sửa cách viết, ngưỡng và nghe thử.
// Nhận SettingsClient qua tham số để test dựng được trang mà không cần lớp ExtensionPreferences.

import Adw from 'gi://Adw';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {tr} from '../lib/i18n.js';
import {setEntryText} from './client.js';

const MAX_HEARD = 30;

function removeChild(group, widget) {
    if (widget.get_parent())
        group.remove(widget);
}

function formatScore(value, lang = 'vi') {
    const text = Number(value).toFixed(2);
    return lang === 'en' ? text : text.replace('.', ',');
}

export const WakePage = GObject.registerClass(
class WakePage extends Adw.PreferencesPage {
    _init(client) {
        super._init({
            title: tr('vi', 'tab_wake'),
            icon_name: 'audio-input-microphone-symbolic',
        });

        this._client = client;
        this._lang = 'vi';
        this._enabled = true;
        this._keywords = [];
        this._threshold = 0.3;
        this._custom = false;
        this._checks = new Map();
        this._dirty = false;
        this._testing = false;
        this._pendingHits = [];
        this._lastFinalRow = null;
        this._heardRows = [];
        this._keywordRows = [];
        this._fixedAdded = false;
        this._guard = false;
        this._loading = false;
        this._window = null;
        this._closeId = 0;
        this._pageId = 0;
        this._voice = {samples: 0, enabled: true, active: false, threshold: 0.8, defaultThreshold: 0.8};
        this._enrolling = false;
        this._enrollCount = 0;
        this._enrollAccepted = 0;
        this._voiceThresholdTimer = 0;

        this.keywordGroup = new Adw.PreferencesGroup({title: 'Cách viết'});

        this.explainRow = new Adw.ActionRow({
            title: 'Giải thích',
            subtitle: 'Model đánh thức học tiếng Anh, nên ghi theo cách nó nghe giọng mình; dùng phần Nghe thử để biết.',
            subtitle_lines: 0,
        });

        this.voiceHintRow = new Adw.ActionRow({
            title: 'Đang dò bằng mẫu giọng; cách viết chỉ dùng khi tắt mẫu giọng.',
            visible: false,
        });

        this.addEntry = new Adw.EntryRow({title: 'Thêm cách viết'});
        this.addEntry.set_show_apply_button(true);
        this.addEntry.connect('apply', () => this._onAddKeyword());

        this.thresholdSpin = new Adw.SpinRow({
            title: 'Ngưỡng',
            subtitle: 'Thấp: dễ bắt hơn nhưng dễ bắt nhầm',
            digits: 2,
            adjustment: new Gtk.Adjustment({
                lower: 0.05,
                upper: 0.95,
                step_increment: 0.05,
                page_increment: 0.1,
                value: 0.3,
            }),
        });
        this.thresholdSpin.connect('notify::value', () => this._onThresholdChanged());

        this.modeRow = new Adw.ActionRow({title: 'Đang dùng mặc định'});

        this.buttons = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 12,
            halign: Gtk.Align.CENTER,
        });
        this.buttons.set_margin_top(6);
        this.buttons.set_margin_bottom(6);
        this.saveButton = new Gtk.Button({label: 'Lưu'});
        this.saveButton.add_css_class('suggested-action');
        this.saveButton.connect('clicked', () => this._onSave());
        this.resetButton = new Gtk.Button({label: 'Khôi phục mặc định'});
        this.resetButton.connect('clicked', () => this._onReset());
        this.buttons.append(this.saveButton);
        this.buttons.append(this.resetButton);

        this._fixedWidgets = [this.explainRow, this.voiceHintRow, this.addEntry, this.thresholdSpin, this.modeRow,
            this.buttons];
        this._rebuildKeywordGroup();

        this.voiceGroup = new Adw.PreferencesGroup({
            title: 'Giọng của bạn',
            description: 'Ghi vài lần bạn nói từ đánh thức để Islet nhận theo giọng bạn. Giọng khác (video, người ' +
                'bên cạnh) khó làm nó bật nhầm.',
        });

        this.voiceStatusRow = new Adw.ActionRow({title: 'Chưa ghi mẫu giọng: đang dò bằng cách viết'});
        this.voiceGroup.add(this.voiceStatusRow);

        this.voiceSwitch = new Adw.SwitchRow({title: 'Dùng mẫu giọng', visible: false});
        this.voiceSwitch.connect('notify::active', () => this._onVoiceEnabledChanged());
        this.voiceGroup.add(this.voiceSwitch);

        this.voiceThresholdSpin = new Adw.SpinRow({
            title: 'Ngưỡng mẫu giọng',
            subtitle: 'Cao: khó bắt nhầm nhưng dễ lỡ',
            digits: 2,
            adjustment: new Gtk.Adjustment({
                lower: 0.6,
                upper: 0.95,
                step_increment: 0.01,
                page_increment: 0.05,
                value: 0.8,
            }),
        });
        this.voiceThresholdSpin.connect('notify::value', () => this._onVoiceThresholdChanged());
        this.voiceGroup.add(this.voiceThresholdSpin);

        this.consistencyRow = new Adw.ActionRow({visible: false});
        this.consistencyRow.add_css_class('warning');
        this.voiceGroup.add(this.consistencyRow);

        this.voiceButtons = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 12,
            halign: Gtk.Align.CENTER,
        });
        this.voiceButtons.set_margin_top(6);
        this.voiceButtons.set_margin_bottom(6);
        this.enrollButton = new Gtk.Button({label: 'Ghi mẫu giọng'});
        this.enrollButton.add_css_class('suggested-action');
        this.enrollButton.connect('clicked', () => this._onEnroll());
        this.deleteButton = new Gtk.Button({label: 'Xoá mẫu giọng'});
        this.deleteButton.connect('clicked', () => this._onDeleteVoice());
        this.voiceButtons.append(this.enrollButton);
        this.voiceButtons.append(this.deleteButton);
        this.voiceGroup.add(this.voiceButtons);

        this.enrollBox = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 6,
            margin_start: 12,
            margin_end: 12,
            margin_top: 6,
            margin_bottom: 6,
            visible: false,
        });
        this.enrollInstruction = new Gtk.Label({label: '', xalign: 0, wrap: true});
        this.enrollLevel = new Gtk.LevelBar({min_value: 0, max_value: 1, value: 0});
        this.enrollProgress = new Gtk.Label({label: '', xalign: 0});
        this.enrollMessage = new Gtk.Label({label: '', xalign: 0, wrap: true});
        this.enrollMessage.add_css_class('warning');
        this.enrollCancel = new Gtk.Button({label: 'Huỷ', halign: Gtk.Align.START});
        this.enrollCancel.connect('clicked', () => this.stopEnroll());
        this.enrollBox.append(this.enrollInstruction);
        this.enrollBox.append(this.enrollLevel);
        this.enrollBox.append(this.enrollProgress);
        this.enrollBox.append(this.enrollMessage);
        this.enrollBox.append(this.enrollCancel);
        this.voiceGroup.add(this.enrollBox);

        this.testGroup = new Adw.PreferencesGroup({
            title: 'Nghe thử',
            description: 'Bấm bắt đầu rồi nói thử vài lần. Mỗi câu hiện chữ mà model đánh thức nghe được; câu nào ' +
                'chưa bắt được thì bấm Thêm để ghi nó thành một cách viết.',
        });
        this.wakeToggleGroup = new Adw.PreferencesGroup({
            title: tr(this._lang, 'grp_wake_toggle'),
        });
        this.wakeEnabledRow = new Adw.SwitchRow({
            title: tr(this._lang, 'wake_enabled_title'),
            subtitle: tr(this._lang, 'wake_enabled_sub'),
            active: true,
        });
        this.wakeEnabledRow.connect('notify::active', () => this._onWakeEnabledChanged());
        this.wakeToggleGroup.add(this.wakeEnabledRow);
        this.add(this.wakeToggleGroup);

        // Mẫu giọng là cách nên dùng khi model đánh thức không nghe đúng giọng mình, nên đặt trên cùng.
        this.add(this.voiceGroup);
        this.add(this.testGroup);

        this.testRow = new Adw.ActionRow({title: 'Nghe thử'});
        this.testToggle = new Gtk.Button({label: 'Bắt đầu nghe thử', valign: Gtk.Align.CENTER});
        this.testToggle.connect('clicked', () => this._onToggleTest());
        this.testRow.add_suffix(this.testToggle);
        this.testGroup.add(this.testRow);

        this.levelBar = new Gtk.LevelBar({min_value: 0, max_value: 1, value: 0});
        this.levelBar.set_margin_start(12);
        this.levelBar.set_margin_end(12);
        this.levelBar.set_margin_top(6);
        this.levelBar.set_margin_bottom(6);
        this.testGroup.add(this.levelBar);

        this.partialLabel = new Gtk.Label({label: '', xalign: 0});
        this.partialLabel.add_css_class('dim-label');
        this.partialLabel.set_margin_start(12);
        this.partialLabel.set_margin_end(12);
        this.testGroup.add(this.partialLabel);

        this.noteLabel = new Gtk.Label({label: 'Lúc nghe thử, hòn đảo không bật.', xalign: 0, wrap: true});
        this.noteLabel.add_css_class('dim-label');
        this.noteLabel.set_margin_start(12);
        this.noteLabel.set_margin_end(12);
        this.noteLabel.set_margin_bottom(6);
        this.testGroup.add(this.noteLabel);

        this.heardGroup = new Adw.PreferencesGroup({title: 'Câu đã nghe'});
        this.add(this.heardGroup);
        // Danh sách cách viết dài (mặc định 35 dòng) nên đặt sau phần nghe thử.
        this.add(this.keywordGroup);

        this._client.connect('daemon-changed', (_client, running) => this._onDaemonChanged(running));
        this._client.connect('wake-test-heard', (_client, text, tokens, final) => this._onHeard(text, tokens, final));
        this._client.connect('wake-test-hit', (_client, keyword, phrase) => this._onHit(keyword, phrase));
        this._client.connect('wake-test-level', (_client, level) => this._onLevel(level));
        this._client.connect('wake-test-stopped', (_client, reason) => this._onStopped(reason));
        this._client.connect('wake-test-score', (_client, score, threshold) => this._onScore(score, threshold));
        this._client.connect('voice-enroll-step', (_client, accepted, count, message) =>
            this._onEnrollStep(accepted, count, message));
        this._client.connect('voice-enroll-done', (_client, count, consistency) =>
            this._onEnrollDone(count, consistency));
        this._client.connect('voice-enroll-stopped', (_client, reason) => this._onEnrollStopped(reason));

        this._reload();
    }

    setLanguage(lang) {
        this._lang = lang === 'en' ? 'en' : 'vi';
        this.title = tr(this._lang, 'tab_wake');
        this.wakeToggleGroup.title = tr(this._lang, 'grp_wake_toggle');
        this.wakeEnabledRow.title = tr(this._lang, 'wake_enabled_title');
        this.wakeEnabledRow.subtitle = tr(this._lang, 'wake_enabled_sub');

        this.voiceGroup.title = tr(this._lang, 'wake_grp_voice');
        this.voiceGroup.description = tr(this._lang, 'wake_voice_desc');
        this.voiceSwitch.title = tr(this._lang, 'wake_voice_switch');
        this.voiceThresholdSpin.title = tr(this._lang, 'wake_voice_threshold');
        this.voiceThresholdSpin.subtitle = tr(this._lang, 'wake_voice_threshold_sub');
        this.deleteButton.label = tr(this._lang, 'wake_btn_delete_voice');
        this.enrollCancel.label = tr(this._lang, 'wake_btn_cancel');

        this.testGroup.title = tr(this._lang, 'wake_grp_test');
        this.testGroup.description = tr(this._lang, 'wake_test_desc');
        this.testRow.title = tr(this._lang, 'wake_test_row');
        this.testToggle.label = tr(this._lang, this._testing ? 'wake_btn_stop' : 'wake_btn_start_test');
        this.noteLabel.label = tr(this._lang, 'wake_test_note');

        this.heardGroup.title = tr(this._lang, 'wake_grp_heard');
        this.keywordGroup.title = tr(this._lang, 'wake_grp_keyword');
        this.explainRow.title = tr(this._lang, 'wake_explain_title');
        this.explainRow.subtitle = tr(this._lang, 'wake_explain_sub');
        this.voiceHintRow.title = tr(this._lang, 'wake_voice_hint');
        this.addEntry.title = tr(this._lang, 'wake_add_entry');
        this.thresholdSpin.title = tr(this._lang, 'wake_threshold');
        this.thresholdSpin.subtitle = tr(this._lang, 'wake_threshold_sub');
        this.modeRow.title = tr(this._lang, this._custom ? 'wake_mode_custom' : 'wake_mode_default');
        this.saveButton.label = tr(this._lang, 'wake_btn_save');
        this.resetButton.label = tr(this._lang, 'wake_btn_reset');
        for (const item of this._keywordRows)
            item.remove.tooltip_text = tr(this._lang, 'wake_tip_remove');
        for (const entry of this._heardRows) {
            if (entry.addButton)
                entry.addButton.label = tr(this._lang, 'wake_btn_add');
        }
        this._renderVoice();
        if (this._enrolling)
            this._updateEnrollUi();
    }

    _toast(message) {
        const root = this.get_root();
        if (root && typeof root.add_toast === 'function')
            root.add_toast(new Adw.Toast({title: message, timeout: 2}));
        else
            console.warn(`Islet prefs: ${message}`);
    }

    _detachWindowSignals() {
        if (!this._window)
            return;
        if (this._closeId)
            this._window.disconnect(this._closeId);
        if (this._pageId)
            this._window.disconnect(this._pageId);
        this._closeId = 0;
        this._pageId = 0;
        this._window = null;
    }

    /** Nối trang với cửa sổ để đóng cửa sổ hay rời trang thì dừng nghe thử. */
    attachWindow(window) {
        if (this._window === window)
            return;
        this._detachWindowSignals();
        this._window = window;
        if (!window)
            return;
        this._closeId = window.connect('close-request', () => {
            this.stopTest();
            this.stopEnroll();
            this._flushVoiceThreshold();
            return false;
        });
        this._pageId = window.connect('notify::visible-page', () => {
            if (window.get_visible_page() !== this) {
                this.stopTest();
                this.stopEnroll();
            }
        });
    }

    _setSensitive(running) {
        this.wakeToggleGroup.sensitive = running;
        const active = running && this._enabled;
        this.keywordGroup.sensitive = active;
        this.testGroup.sensitive = active;
        this.heardGroup.sensitive = active;
        this.voiceGroup.sensitive = active;
    }

    _onWakeEnabledChanged() {
        if (this._guard)
            return;
        const enabled = this.wakeEnabledRow.get_active();
        if (enabled === this._enabled)
            return;
        this._enabled = enabled;
        this._setSensitive(this._client.running);
        if (!enabled) {
            this.stopTest();
            this.stopEnroll();
        }
        this._client.setWake({enabled}).then(([wake]) => {
            if (this._dirty) {
                this._enabled = wake.enabled !== undefined ? !!wake.enabled : this._enabled;
                this._guard = true;
                this.wakeEnabledRow.set_active(this._enabled);
                this._guard = false;
                this._setSensitive(this._client.running);
            } else {
                this._applyWake(wake);
            }
        }).catch(e => {
            this._toast(e.message);
            this._reload();
        });
    }

    _onDaemonChanged(running) {
        this._setSensitive(running);
        if (running)
            this._reload();
    }

    async _reload() {
        if (this._loading)
            return;
        this._loading = true;
        try {
            await this._client.ready();
            this._setSensitive(this._client.running);
            if (!this._client.running)
                return;
            const [wake] = await this._client.getWake();
            this._applyWake(wake);
            await this._checkKeywords();
        } catch (e) {
            this._toast(e.message);
        } finally {
            this._loading = false;
        }
    }

    _applyWake(wake) {
        this._enabled = wake.enabled !== undefined ? !!wake.enabled : true;
        this._keywords = [...(wake.keywords ?? [])];
        this._threshold = wake.threshold ?? 0.3;
        this._custom = !!wake.custom;
        this._voice = {
            samples: wake.voice_samples ?? 0,
            enabled: wake.voice_enabled ?? true,
            active: !!wake.voice_active,
            threshold: wake.voice_threshold ?? 0.8,
            defaultThreshold: wake.voice_default_threshold ?? 0.8,
        };
        this._dirty = false;
        this._guard = true;
        this.wakeEnabledRow.set_active(this._enabled);
        this.thresholdSpin.set_value(this._threshold);
        this.voiceSwitch.active = this._voice.enabled;
        this.voiceThresholdSpin.set_value(this._voice.threshold);
        this._guard = false;
        this.modeRow.title = tr(this._lang, this._custom ? 'wake_mode_custom' : 'wake_mode_default');
        this._setSensitive(this._client.running);
        this._renderKeywords();
        this._renderVoice();
        this._updateSave();
    }

    _rebuildKeywordGroup() {
        for (const {row} of this._keywordRows)
            removeChild(this.keywordGroup, row);
        this._keywordRows = [];
        if (this._fixedAdded) {
            for (const widget of this._fixedWidgets)
                removeChild(this.keywordGroup, widget);
        }
        this.keywordGroup.add(this.explainRow);
        this.keywordGroup.add(this.voiceHintRow);
        this.keywordGroup.add(this.addEntry);
        for (const keyword of this._keywords) {
            const check = this._checks.get(keyword);
            const row = new Adw.ActionRow({
                title: keyword,
                subtitle: check ? check.detail : '',
            });
            if (check && !check.ok)
                row.add_suffix(new Gtk.Image({icon_name: 'dialog-warning-symbolic', valign: Gtk.Align.CENTER}));
            const remove = new Gtk.Button({
                icon_name: 'user-trash-symbolic',
                valign: Gtk.Align.CENTER,
                tooltip_text: tr(this._lang, 'wake_tip_remove'),
            });
            remove.add_css_class('flat');
            remove.connect('clicked', () => this._removeKeyword(keyword));
            row.add_suffix(remove);
            this.keywordGroup.add(row);
            this._keywordRows.push({keyword, row, remove});
        }
        this.keywordGroup.add(this.thresholdSpin);
        this.keywordGroup.add(this.modeRow);
        this.keywordGroup.add(this.buttons);
        this._fixedAdded = true;
    }

    _renderKeywords() {
        this._rebuildKeywordGroup();
    }

    async _checkKeywords() {
        const seq = (this._checkSeq = (this._checkSeq ?? 0) + 1);
        if (this._keywords.length === 0) {
            this._checks = new Map();
            this._renderKeywords();
            this._updateSave();
            return;
        }
        const [results] = await this._client.checkKeywords(this._keywords);
        if (seq !== this._checkSeq)
            return;
        this._checks = new Map(results.map(([keyword, ok, detail]) => [keyword, {ok, detail}]));
        this._renderKeywords();
        this._updateSave();
    }

    _updateSave() {
        const valid = this._keywords.length > 0 &&
            this._keywords.every(keyword => this._checks.get(keyword)?.ok);
        this.saveButton.sensitive = this._dirty && valid;
    }

    _onAddKeyword() {
        const text = this.addEntry.get_text().trim().toUpperCase();
        if (!text)
            return;
        setEntryText(this.addEntry, '');
        if (this._keywords.includes(text))
            return;
        this._keywords.push(text);
        this._dirty = true;
        this._checkKeywords().catch(e => this._toast(e.message));
    }

    _removeKeyword(keyword) {
        const index = this._keywords.indexOf(keyword);
        if (index < 0)
            return;
        this._keywords.splice(index, 1);
        this._dirty = true;
        this._checkKeywords().catch(e => this._toast(e.message));
    }

    _onThresholdChanged() {
        if (this._guard)
            return;
        this._threshold = this.thresholdSpin.get_value();
        this._dirty = true;
        this._updateSave();
    }

    async _onSave() {
        try {
            const [wake] = await this._client.setWake({keywords: this._keywords, threshold: this._threshold});
            this._applyWake(wake);
            await this._checkKeywords();
            this._toast(tr(this._lang, 'wake_toast_saved'));
        } catch (e) {
            this._toast(e.message);
        }
    }

    _onReset() {
        const dialog = new Adw.AlertDialog({
            heading: tr(this._lang, 'wake_reset_heading'),
            body: tr(this._lang, 'wake_reset_body'),
        });
        dialog.add_response('cancel', tr(this._lang, 'wake_btn_cancel'));
        dialog.add_response('ok', tr(this._lang, 'wake_reset_ok'));
        dialog.set_response_appearance('ok', Adw.ResponseAppearance.DESTRUCTIVE);
        dialog.connect('response', (_dialog, response) => {
            if (response !== 'ok')
                return;
            this._client.setWake({reset: true}).then(([wake]) => {
                this._applyWake(wake);
                return this._checkKeywords();
            }).catch(e => this._toast(e.message));
        });
        dialog.present(this.get_root());
    }

    async _onToggleTest() {
        if (this._testing) {
            await this.stopTest();
            return;
        }
        try {
            await this._client.startWakeTest({keywords: this._keywords, threshold: this._threshold});
            this._testing = true;
            this.testToggle.label = tr(this._lang, 'wake_btn_stop');
            this._clearHeard();
            this._updateButtons();
        } catch (e) {
            this._toast(e.message);
        }
    }

    async stopTest() {
        if (!this._testing)
            return;
        this._testing = false;
        this.testToggle.label = tr(this._lang, 'wake_btn_start_test');
        this._updateButtons();
        try {
            await this._client.stopWakeTest();
        } catch (e) {
            this._toast(e.message);
        }
    }

    _clearHeard() {
        for (const entry of this._heardRows)
            removeChild(this.heardGroup, entry.row);
        this._heardRows = [];
        this._lastFinalRow = null;
        this._pendingHits = [];
        this.partialLabel.set_text('');
    }

    _renderHeard() {
        for (const entry of this._heardRows)
            removeChild(this.heardGroup, entry.row);
        for (const entry of this._heardRows)
            this.heardGroup.add(entry.row);
    }

    _onHeard(text, tokens, final) {
        if (!final) {
            this.partialLabel.set_text(text);
            return;
        }
        this.partialLabel.set_text('');
        const row = new Adw.ActionRow({title: text, subtitle: tokens});
        const hitBox = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
            valign: Gtk.Align.CENTER,
        });
        row.add_suffix(hitBox);
        const addButton = new Gtk.Button({label: tr(this._lang, 'wake_btn_add'), valign: Gtk.Align.CENTER});
        addButton.add_css_class('flat');
        addButton.connect('clicked', () => this._addHeardKeyword(text));
        row.add_suffix(addButton);
        const entry = {text, tokens, row, hitBox, addButton, hitLabels: []};
        this._heardRows.unshift(entry);
        if (this._heardRows.length > MAX_HEARD) {
            const old = this._heardRows.pop();
            removeChild(this.heardGroup, old.row);
        }
        this._renderHeard();
        this._lastFinalRow = entry;
        for (const [keyword, phrase] of this._pendingHits)
            this._attachHit(entry, keyword, phrase);
        this._pendingHits = [];
    }

    _onHit(keyword, phrase) {
        if (this._lastFinalRow)
            this._attachHit(this._lastFinalRow, keyword, phrase);
        else
            this._pendingHits.push([keyword, phrase]);
    }

    _attachHit(entry, keyword, phrase) {
        const label = new Gtk.Label({
            label: keyword === 'VOICE'
                ? tr(this._lang, 'wake_hit_voice')
                : tr(this._lang, 'wake_hit_phrase', {phrase: phrase || keyword}),
            valign: Gtk.Align.CENTER,
        });
        label.add_css_class('success');
        label.add_css_class('bold');
        entry.hitBox.append(label);
        entry.hitLabels.push(label);
    }

    _onLevel(level) {
        const value = Math.max(0, Math.min(1, level));
        this.levelBar.set_value(value);
        if (this._enrolling)
            this.enrollLevel.set_value(value);
    }

    _onStopped(reason) {
        this._testing = false;
        this.testToggle.label = tr(this._lang, 'wake_btn_start_test');
        this.levelBar.set_value(0);
        this.partialLabel.set_text('');
        this._updateButtons();
        if (reason)
            this._toast(reason === 'timeout' ? tr(this._lang, 'wake_toast_test_timeout') : reason);
    }

    _renderVoice() {
        const {samples, enabled, active} = this._voice;
        if (samples === 0)
            this.voiceStatusRow.title = tr(this._lang, 'wake_voice_empty');
        else if (enabled)
            this.voiceStatusRow.title = tr(this._lang, 'wake_voice_active', {n: samples});
        else
            this.voiceStatusRow.title = tr(this._lang, 'wake_voice_off', {n: samples});
        this.voiceSwitch.visible = samples > 0;
        this.voiceThresholdSpin.visible = samples > 0;
        this.deleteButton.visible = samples > 0;
        this.enrollButton.label = tr(this._lang, samples > 0 ? 'wake_btn_reenroll' : 'wake_btn_enroll');
        this.voiceHintRow.visible = active;
        if (samples === 0)
            this.consistencyRow.visible = false;
    }

    _updateButtons() {
        this.testToggle.sensitive = !this._enrolling;
        this.enrollButton.sensitive = !this._testing;
        this.deleteButton.sensitive = !this._enrolling && !this._testing;
    }

    _updateEnrollUi() {
        const k = Math.min(this._enrollAccepted + 1, this._enrollCount);
        this.enrollInstruction.set_text(
            tr(this._lang, 'wake_enroll_inst', {k, total: this._enrollCount}));
        this.enrollProgress.set_text(
            tr(this._lang, 'wake_enroll_progress', {accepted: this._enrollAccepted, total: this._enrollCount}));
    }

    async _onEnroll() {
        if (this._enrolling)
            return;
        this._enrolling = true;
        this._updateButtons();
        try {
            const count = await this._client.startVoiceEnroll({});
            this._enrollCount = count;
            this._enrollAccepted = 0;
            this.consistencyRow.visible = false;
            this.enrollMessage.set_text('');
            this.enrollLevel.set_value(0);
            this.enrollBox.visible = true;
            this._updateEnrollUi();
        } catch (e) {
            this._enrolling = false;
            this._updateButtons();
            this._toast(e.message);
        }
    }

    stopEnroll() {
        if (!this._enrolling)
            return;
        this._enrolling = false;
        this.enrollBox.visible = false;
        this.enrollLevel.set_value(0);
        this._updateButtons();
        this._client.stopVoiceEnroll().catch(e => this._toast(e.message));
    }

    _onEnrollStep(accepted, count, message) {
        if (!this._enrolling)
            return;
        this._enrollAccepted = count;
        this.enrollMessage.set_text(accepted ? '' : message);
        this._updateEnrollUi();
    }

    _onEnrollDone(count, consistency) {
        this._enrolling = false;
        this.enrollBox.visible = false;
        this.enrollLevel.set_value(0);
        this._updateButtons();
        this._toast(tr(this._lang, 'wake_toast_voice_saved', {n: count}));
        this._reload().then(() => {
            if (consistency < this._voice.threshold)
                this._showConsistencyWarning(consistency);
        }).catch(e => this._toast(e.message));
    }

    _showConsistencyWarning(consistency) {
        this.consistencyRow.title = tr(this._lang, 'wake_consistency_title', {score: formatScore(consistency, this._lang)});
        this.consistencyRow.subtitle = tr(this._lang, 'wake_consistency_sub');
        this.consistencyRow.visible = true;
    }

    _onEnrollStopped(reason) {
        if (!this._enrolling)
            return;
        this._enrolling = false;
        this.enrollBox.visible = false;
        this.enrollLevel.set_value(0);
        this._updateButtons();
        if (reason)
            this._toast(reason === 'timeout' ? tr(this._lang, 'wake_toast_enroll_timeout') : reason);
    }

    _onVoiceEnabledChanged() {
        if (this._guard)
            return;
        const enabled = this.voiceSwitch.active;
        this._client.setWake({voice_enabled: enabled}).then(([wake]) => this._applyWake(wake))
            .catch(e => {
                this._toast(e.message);
                this._reload();
            });
    }

    _onVoiceThresholdChanged() {
        if (this._guard)
            return;
        if (this._voiceThresholdTimer)
            GLib.source_remove(this._voiceThresholdTimer);
        this._voiceThresholdTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 600, () => {
            this._voiceThresholdTimer = 0;
            this._saveVoiceThreshold();
            return GLib.SOURCE_REMOVE;
        });
    }

    _saveVoiceThreshold() {
        const value = this.voiceThresholdSpin.get_value();
        this._client.setWake({voice_threshold: value}).then(([wake]) => this._applyWake(wake))
            .catch(e => this._toast(e.message));
    }

    // Đóng cửa sổ khi ngưỡng vừa đổi chưa kịp lưu: lưu ngay thay vì bỏ.
    _flushVoiceThreshold() {
        if (!this._voiceThresholdTimer)
            return;
        GLib.source_remove(this._voiceThresholdTimer);
        this._voiceThresholdTimer = 0;
        this._saveVoiceThreshold();
    }

    _onDeleteVoice() {
        const dialog = new Adw.AlertDialog({
            heading: tr(this._lang, 'wake_del_voice_heading'),
            body: tr(this._lang, 'wake_del_voice_body'),
        });
        dialog.add_response('cancel', tr(this._lang, 'wake_btn_cancel'));
        dialog.add_response('ok', tr(this._lang, 'wake_del_voice_ok'));
        dialog.set_response_appearance('ok', Adw.ResponseAppearance.DESTRUCTIVE);
        dialog.connect('response', (_dialog, response) => {
            if (response !== 'ok')
                return;
            this._client.setWake({voice_delete: true}).then(([wake]) => {
                this._applyWake(wake);
                this._toast(tr(this._lang, 'wake_toast_voice_deleted'));
            }).catch(e => this._toast(e.message));
        });
        this.deleteDialog = dialog;
        dialog.present(this.get_root());
    }

    _onScore(score, threshold) {
        const hit = score >= threshold;
        const title = tr(this._lang, 'wake_score_title', {
            score: formatScore(score, this._lang),
            threshold: formatScore(threshold, this._lang),
        });
        const row = new Adw.ActionRow({title, subtitle: tr(this._lang, hit ? 'wake_score_hit' : 'wake_score_miss')});
        const hitBox = new Gtk.Box({
            orientation: Gtk.Orientation.HORIZONTAL,
            spacing: 6,
            valign: Gtk.Align.CENTER,
        });
        row.add_suffix(hitBox);
        const entry = {text: title, tokens: row.get_subtitle(), row, hitBox, addButton: null, hitLabels: []};
        this._heardRows.unshift(entry);
        if (this._heardRows.length > MAX_HEARD) {
            const old = this._heardRows.pop();
            removeChild(this.heardGroup, old.row);
        }
        this._renderHeard();
        for (const [keyword, phrase] of this._pendingHits)
            this._attachHit(entry, keyword, phrase);
        this._pendingHits = [];
    }

    _addHeardKeyword(text) {
        const keyword = text.trim().toUpperCase();
        if (!keyword || this._keywords.includes(keyword))
            return;
        this._keywords.push(keyword);
        this._dirty = true;
        this._checkKeywords().catch(e => this._toast(e.message));
    }
});
