// Trang "Từ đánh thức" của cửa sổ cài đặt: sửa cách viết, ngưỡng và nghe thử.
// Nhận SettingsClient qua tham số để test dựng được trang mà không cần lớp ExtensionPreferences.

import Adw from 'gi://Adw';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

const MAX_HEARD = 30;

function removeChild(group, widget) {
    if (widget.get_parent())
        group.remove(widget);
}

export const WakePage = GObject.registerClass(
class WakePage extends Adw.PreferencesPage {
    _init(client) {
        super._init({
            title: 'Từ đánh thức',
            icon_name: 'audio-input-microphone-symbolic',
        });

        this._client = client;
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

        this.keywordGroup = new Adw.PreferencesGroup({title: 'Cách viết'});

        this.explainRow = new Adw.ActionRow({
            title: 'Giải thích',
            subtitle: 'Model đánh thức học tiếng Anh, nên ghi theo cách nó nghe giọng mình; dùng phần Nghe thử để biết.',
            subtitle_lines: 0,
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

        this._fixedWidgets = [this.explainRow, this.addEntry, this.thresholdSpin, this.modeRow, this.buttons];
        this._rebuildKeywordGroup();

        this.testGroup = new Adw.PreferencesGroup({
            title: 'Nghe thử',
            description: 'Bấm bắt đầu rồi nói thử vài lần. Mỗi câu hiện chữ mà model đánh thức nghe được; câu nào ' +
                'chưa bắt được thì bấm Thêm để ghi nó thành một cách viết.',
        });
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

        this._reload();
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
            return false;
        });
        this._pageId = window.connect('notify::visible-page', () => {
            if (window.get_visible_page() !== this)
                this.stopTest();
        });
    }

    _setSensitive(running) {
        this.keywordGroup.sensitive = running;
        this.testGroup.sensitive = running;
        this.heardGroup.sensitive = running;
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
        this._keywords = [...(wake.keywords ?? [])];
        this._threshold = wake.threshold ?? 0.3;
        this._custom = !!wake.custom;
        this._dirty = false;
        this._guard = true;
        this.thresholdSpin.set_value(this._threshold);
        this._guard = false;
        this.modeRow.title = this._custom ? 'Đang dùng bản đã chỉnh' : 'Đang dùng mặc định';
        this._renderKeywords();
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
                tooltip_text: 'Xoá cách viết',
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
        this.addEntry.set_text('');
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
            this._toast('Đã lưu');
        } catch (e) {
            this._toast(e.message);
        }
    }

    _onReset() {
        const dialog = new Adw.AlertDialog({
            heading: 'Khôi phục mặc định?',
            body: 'Bỏ mọi cách viết và ngưỡng đã chỉnh, quay về cấu hình mặc định.',
        });
        dialog.add_response('cancel', 'Huỷ');
        dialog.add_response('ok', 'Khôi phục');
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
            this.testToggle.label = 'Dừng';
            this._clearHeard();
        } catch (e) {
            this._toast(e.message);
        }
    }

    async stopTest() {
        if (!this._testing)
            return;
        this._testing = false;
        this.testToggle.label = 'Bắt đầu nghe thử';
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
        const addButton = new Gtk.Button({label: 'Thêm', valign: Gtk.Align.CENTER});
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
        const label = new Gtk.Label({label: `Bắt được: ${phrase || keyword}`, valign: Gtk.Align.CENTER});
        label.add_css_class('success');
        label.add_css_class('bold');
        entry.hitBox.append(label);
        entry.hitLabels.push(label);
    }

    _onLevel(level) {
        this.levelBar.set_value(Math.max(0, Math.min(1, level)));
    }

    _onStopped(reason) {
        this._testing = false;
        this.testToggle.label = 'Bắt đầu nghe thử';
        this.levelBar.set_value(0);
        this.partialLabel.set_text('');
        if (reason)
            this._toast(reason === 'timeout' ? 'Hết 2 phút nghe thử' : reason);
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
