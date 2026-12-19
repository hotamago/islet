// Trang "Chung" (cài đặt chung + giao diện hòn đảo): ngôn ngữ, tự kiểm tra cập nhật, màu, biểu tượng, phím tắt.
// Giữ tên export AppearancePage để tương thích với các test sẵn có.

import Adw from 'gi://Adw';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {resolveLang, tr} from '../lib/i18n.js';
import {setEntryText} from './client.js';

const LANGUAGES = [
    ['vi', 'gen_lang_vi'],
    ['en', 'gen_lang_en'],
    ['auto', 'gen_lang_auto'],
];

const THEMES = [
    ['auto', 'app_theme_auto'],
    ['dark', 'app_theme_dark'],
    ['light', 'app_theme_light'],
];

const AVATARS = [
    ['neko', 'app_avatar_neko'],
    ['orb', 'app_avatar_orb'],
];

export const AppearancePage = GObject.registerClass(
class AppearancePage extends Adw.PreferencesPage {
    _init(settings, client = null, onLangChanged = null) {
        const initLang = resolveLang(settings.get_string('language'));
        super._init({
            title: tr(initLang, 'tab_general'),
            icon_name: 'preferences-system-symbolic',
        });

        this._settings = settings;
        this._client = client;
        this._onLangChanged = onLangChanged;
        this._lang = initLang;
        this._guard = false;
        this._checkUpdates = true;

        // --- Nhóm Chung ---
        this.generalGroup = new Adw.PreferencesGroup({title: tr(this._lang, 'grp_general')});
        this.add(this.generalGroup);

        this.languageRow = new Adw.ComboRow({
            title: tr(this._lang, 'gen_lang_title'),
            subtitle: tr(this._lang, 'gen_lang_sub'),
        });
        this.languageRow.set_model(Gtk.StringList.new(LANGUAGES.map(([, k]) => tr(this._lang, k))));
        this.languageRow.connect('notify::selected', () => this._onLanguage());
        this.generalGroup.add(this.languageRow);

        this.checkUpdatesRow = new Adw.SwitchRow({
            title: tr(this._lang, 'gen_update_title'),
            subtitle: tr(this._lang, 'gen_update_sub'),
            active: true,
            sensitive: !!this._client,
        });
        this.checkUpdatesRow.connect('notify::active', () => this._onCheckUpdates());
        this.generalGroup.add(this.checkUpdatesRow);

        // --- Nhóm Hòn đảo ---
        this.appearanceGroup = new Adw.PreferencesGroup({title: tr(this._lang, 'grp_appearance')});
        this.add(this.appearanceGroup);

        this.themeRow = new Adw.ComboRow({title: tr(this._lang, 'app_theme_title')});
        this.themeRow.set_model(Gtk.StringList.new(THEMES.map(([, k]) => tr(this._lang, k))));
        this.themeRow.connect('notify::selected', () => this._onTheme());
        this.appearanceGroup.add(this.themeRow);

        this.avatarRow = new Adw.ComboRow({
            title: tr(this._lang, 'app_avatar_title'),
            subtitle: tr(this._lang, 'app_avatar_sub'),
        });
        this.avatarRow.set_model(Gtk.StringList.new(AVATARS.map(([, k]) => tr(this._lang, k))));
        this.avatarRow.connect('notify::selected', () => this._onAvatar());
        this.appearanceGroup.add(this.avatarRow);

        this.indicatorSwitch = new Adw.SwitchRow({
            title: tr(this._lang, 'app_indicator_title'),
            subtitle: tr(this._lang, 'app_indicator_sub'),
        });
        this.indicatorSwitch.connect('notify::active', () => this._onIndicator());
        this.appearanceGroup.add(this.indicatorSwitch);

        this.offsetRow = new Adw.SpinRow({
            title: tr(this._lang, 'app_offset_title'),
            subtitle: tr(this._lang, 'app_offset_sub'),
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

        this.shortcutRow = new Adw.EntryRow({title: tr(this._lang, 'app_shortcut_title')});
        this.shortcutRow.set_show_apply_button(true);
        this.shortcutRow.connect('apply', () => this._onShortcut());
        this.appearanceGroup.add(this.shortcutRow);

        this._load();
        this._settingsId = this._settings.connect('changed', () => this._load());
        if (this._client) {
            this._client.connect('daemon-changed', (_c, running) => {
                this.checkUpdatesRow.sensitive = running;
                if (running)
                    this._loadGeneral();
            });
            this._loadGeneral();
        }
    }

    setLanguage(lang) {
        this._lang = lang === 'en' ? 'en' : 'vi';
        this._guard = true;
        this.title = tr(this._lang, 'tab_general');
        this.generalGroup.title = tr(this._lang, 'grp_general');
        this.languageRow.title = tr(this._lang, 'gen_lang_title');
        this.languageRow.subtitle = tr(this._lang, 'gen_lang_sub');
        const langSel = this.languageRow.get_selected();
        this.languageRow.set_model(Gtk.StringList.new(LANGUAGES.map(([, k]) => tr(this._lang, k))));
        this.languageRow.set_selected(langSel);
        this.checkUpdatesRow.title = tr(this._lang, 'gen_update_title');
        this.checkUpdatesRow.subtitle = tr(this._lang, 'gen_update_sub');

        this.appearanceGroup.title = tr(this._lang, 'grp_appearance');
        this.themeRow.title = tr(this._lang, 'app_theme_title');
        const themeSel = this.themeRow.get_selected();
        this.themeRow.set_model(Gtk.StringList.new(THEMES.map(([, k]) => tr(this._lang, k))));
        this.themeRow.set_selected(themeSel);

        this.avatarRow.title = tr(this._lang, 'app_avatar_title');
        this.avatarRow.subtitle = tr(this._lang, 'app_avatar_sub');
        const avatarSel = this.avatarRow.get_selected();
        this.avatarRow.set_model(Gtk.StringList.new(AVATARS.map(([, k]) => tr(this._lang, k))));
        this.avatarRow.set_selected(avatarSel);

        this.indicatorSwitch.title = tr(this._lang, 'app_indicator_title');
        this.indicatorSwitch.subtitle = tr(this._lang, 'app_indicator_sub');
        this.offsetRow.title = tr(this._lang, 'app_offset_title');
        this.offsetRow.subtitle = tr(this._lang, 'app_offset_sub');
        this.shortcutRow.title = tr(this._lang, 'app_shortcut_title');
        this._guard = false;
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
        const langSetting = this._settings.get_string('language');
        const langIdx = LANGUAGES.findIndex(([v]) => v === langSetting);
        this.languageRow.set_selected(langIdx >= 0 ? langIdx : 0);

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

    async _loadGeneral() {
        try {
            await this._client.ready();
            this.checkUpdatesRow.sensitive = this._client.running;
            if (!this._client.running)
                return;
            const [gen] = await this._client.getGeneral();
            this._guard = true;
            this._checkUpdates = !!gen.check_updates;
            this.checkUpdatesRow.set_active(this._checkUpdates);
            this._guard = false;
        } catch (_e) {
            // Daemon cũ có thể chưa có GetGeneral
        }
    }

    async _onLanguage() {
        if (this._guard)
            return;
        const entry = LANGUAGES[this.languageRow.get_selected()];
        if (!entry)
            return;
        const setting = entry[0];
        this._settings.set_string('language', setting);
        const resolved = resolveLang(setting);
        if (this._client?.running) {
            try {
                await this._client.setGeneral({language: setting});
            } catch (_e) {
                // Bỏ qua nếu daemon chưa hỗ trợ
            }
        }
        if (this._onLangChanged)
            this._onLangChanged(resolved);
        else
            this.setLanguage(resolved);
    }

    async _onCheckUpdates() {
        if (this._guard || !this._client?.running)
            return;
        const active = this.checkUpdatesRow.get_active();
        if (active === this._checkUpdates)
            return;
        try {
            const [gen] = await this._client.setGeneral({check_updates: active});
            this._checkUpdates = !!gen.check_updates;
        } catch (e) {
            this._toast(e.message);
            this._guard = true;
            this.checkUpdatesRow.set_active(this._checkUpdates);
            this._guard = false;
        }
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
            this._toast(tr(this._lang, 'app_shortcut_invalid'));
            this._load();
            return;
        }
        this._settings.set_strv('activate-shortcut', [text]);
    }
});
