// Trang "Giao diện" của cửa sổ cài đặt: các khoá GSettings sẵn có của extension.
// Nhận Gio.Settings qua tham số để test dựng được trang mà không cần lớp ExtensionPreferences.

import Adw from 'gi://Adw';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {setEntryText} from './client.js';

const THEMES = [
    ['auto', 'Tự động'],
    ['dark', 'Tối'],
    ['light', 'Sáng'],
];

const AVATARS = [
    ['neko', 'Mèo Neko'],
    ['orb', 'Quả cầu Orb'],
];

export const AppearancePage = GObject.registerClass(
class AppearancePage extends Adw.PreferencesPage {
    _init(settings) {
        super._init({
            title: 'Giao diện',
            icon_name: 'preferences-desktop-appearance-symbolic',
        });

        this._settings = settings;
        this._guard = false;

        this.appearanceGroup = new Adw.PreferencesGroup({title: 'Hòn đảo'});
        this.add(this.appearanceGroup);

        this.themeRow = new Adw.ComboRow({title: 'Màu hòn đảo'});
        this.themeRow.set_model(Gtk.StringList.new(THEMES.map(([, label]) => label)));
        this.themeRow.connect('notify::selected', () => this._onTheme());
        this.appearanceGroup.add(this.themeRow);

        this.avatarRow = new Adw.ComboRow({
            title: 'Biểu tượng hòn đảo',
            subtitle: 'Mèo Neko hoặc quả cầu Orb bên trái viên thuốc',
        });
        this.avatarRow.set_model(Gtk.StringList.new(AVATARS.map(([, label]) => label)));
        this.avatarRow.connect('notify::selected', () => this._onAvatar());
        this.appearanceGroup.add(this.avatarRow);

        this.indicatorSwitch = new Adw.SwitchRow({
            title: 'Hiện biểu tượng trên thanh trên cùng',
            subtitle: 'Bật/tắt nhanh micro, YOLO và mở Cài đặt',
        });
        this.indicatorSwitch.connect('notify::active', () => this._onIndicator());
        this.appearanceGroup.add(this.indicatorSwitch);

        this.offsetRow = new Adw.SpinRow({
            title: 'Khoảng cách từ thanh trên cùng',
            subtitle: 'Tính bằng pixel',
            digits: 0,
            adjustment: new Gtk.Adjustment({
                lower: 0,
                upper: 200,
                step_increment: 1,
                page_increment: 10,
                value: 12,
            }),
        });
        this.offsetRow.connect('notify::value', () => this._onOffset());
        this.appearanceGroup.add(this.offsetRow);

        this.shortcutRow = new Adw.EntryRow({title: 'Phím tắt gọi Islet'});
        this.shortcutRow.set_show_apply_button(true);
        this.shortcutRow.connect('apply', () => this._onShortcut());
        this.appearanceGroup.add(this.shortcutRow);

        this._load();
        this._settingsId = this._settings.connect('changed', () => this._load());
    }

    _toast(message) {
        const root = this.get_root();
        if (root && typeof root.add_toast === 'function')
            root.add_toast(new Adw.Toast({title: message, timeout: 2}));
        else
            console.warn(`Islet prefs: ${message}`);
    }

    _load() {
        this._guard = true;
        const theme = this._settings.get_string('theme');
        const index = THEMES.findIndex(([value]) => value === theme);
        this.themeRow.set_selected(index >= 0 ? index : 0);
        const avatar = this._settings.get_string('avatar');
        const avatarIndex = AVATARS.findIndex(([value]) => value === avatar);
        this.avatarRow.set_selected(avatarIndex >= 0 ? avatarIndex : 0);
        this.indicatorSwitch.set_active(this._settings.get_boolean('show-indicator'));
        this.offsetRow.set_value(this._settings.get_int('top-offset'));
        const shortcuts = this._settings.get_strv('activate-shortcut');
        setEntryText(this.shortcutRow, shortcuts[0] ?? '');
        this._guard = false;
    }

    _onTheme() {
        if (this._guard)
            return;
        const entry = THEMES[this.themeRow.get_selected()];
        if (!entry)
            return;
        this._settings.set_string('theme', entry[0]);
    }

    _onAvatar() {
        if (this._guard)
            return;
        const entry = AVATARS[this.avatarRow.get_selected()];
        if (!entry)
            return;
        this._settings.set_string('avatar', entry[0]);
    }

    _onIndicator() {
        if (this._guard)
            return;
        this._settings.set_boolean('show-indicator', this.indicatorSwitch.get_active());
    }

    _onOffset() {
        if (this._guard)
            return;
        this._settings.set_int('top-offset', Math.round(this.offsetRow.get_value()));
    }

    _onShortcut() {
        const text = this.shortcutRow.get_text().trim();
        const [ok] = Gtk.accelerator_parse(text);
        if (!ok) {
            this._toast('Phím tắt không hợp lệ');
            this._load();
            return;
        }
        this._settings.set_strv('activate-shortcut', [text]);
    }
});
