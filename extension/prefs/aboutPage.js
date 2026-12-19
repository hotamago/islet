// Trang "Giới thiệu" của cửa sổ cài đặt: logo mèo Neko, phiên bản, tác giả, kiểm tra cập nhật và liên kết Ko-fi/GitHub.

import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gtk from 'gi://Gtk';

import {tr} from '../lib/i18n.js';

const KOFI_URL = 'https://ko-fi.com/hotamago';
const GITHUB_URL = 'https://github.com/hotamago/islet';
const ISSUES_URL = 'https://github.com/hotamago/islet/issues';
const RELEASES_URL = 'https://github.com/hotamago/islet/releases';

const ICON_PATH = GLib.build_filenamev([
    GLib.path_get_dirname(GLib.path_get_dirname(GLib.filename_from_uri(import.meta.url)[0])),
    'icon.svg',
]);

function openUri(uri) {
    try {
        Gio.AppInfo.launch_default_for_uri(uri, null);
    } catch (e) {
        console.warn(`Islet prefs: không mở được ${uri}: ${e.message}`);
    }
}

export const AboutPage = GObject.registerClass(
class AboutPage extends Adw.PreferencesPage {
    _init(client, lang = 'vi') {
        super._init({
            title: tr(lang, 'tab_about'),
            icon_name: 'help-about-symbolic',
        });

        this._client = client;
        this._lang = lang;
        this._general = null;
        this._checking = false;

        // Header: icon mèo Neko, tên, mô tả, phiên bản
        const headerGroup = new Adw.PreferencesGroup();
        const hero = new Gtk.Box({
            orientation: Gtk.Orientation.VERTICAL,
            spacing: 8,
            halign: Gtk.Align.CENTER,
            margin_top: 12,
            margin_bottom: 12,
        });
        const icon = GLib.file_test(ICON_PATH, GLib.FileTest.EXISTS)
            ? Gtk.Picture.new_for_filename(ICON_PATH)
            : new Gtk.Image({icon_name: 'audio-input-microphone-symbolic', pixel_size: 96});
        if (icon instanceof Gtk.Picture) {
            icon.set_can_shrink(true);
            icon.set_size_request(96, 96);
        }
        icon.set_halign(Gtk.Align.CENTER);
        hero.append(icon);

        const nameLabel = new Gtk.Label({label: 'Islet', halign: Gtk.Align.CENTER});
        nameLabel.add_css_class('title-1');
        hero.append(nameLabel);

        this._taglineLabel = new Gtk.Label({
            label: tr(this._lang, 'about_tagline'),
            wrap: true,
            justify: Gtk.Justification.CENTER,
            halign: Gtk.Align.CENTER,
        });
        this._taglineLabel.add_css_class('dim-label');
        hero.append(this._taglineLabel);

        this._versionBadge = new Gtk.Label({label: 'v0.1.0', halign: Gtk.Align.CENTER});
        this._versionBadge.add_css_class('caption-heading');
        hero.append(this._versionBadge);

        headerGroup.add(hero);
        this.add(headerGroup);

        // Nhóm Cập nhật
        this.updateGroup = new Adw.PreferencesGroup({title: tr(this._lang, 'grp_updates')});
        this.add(this.updateGroup);

        this.statusRow = new Adw.ActionRow({
            title: tr(this._lang, 'upd_status_title'),
            subtitle: tr(this._lang, 'upd_not_checked'),
        });
        this.openReleaseButton = new Gtk.Button({
            label: tr(this._lang, 'btn_download_update'),
            valign: Gtk.Align.CENTER,
            visible: false,
        });
        this.openReleaseButton.connect('clicked', () => {
            openUri(this._general?.release_url || RELEASES_URL);
        });
        this.checkButton = new Gtk.Button({
            label: tr(this._lang, 'btn_check_update'),
            valign: Gtk.Align.CENTER,
        });
        this.checkButton.add_css_class('suggested-action');
        this.checkButton.connect('clicked', () => this.checkNow());
        this.statusRow.add_suffix(this.openReleaseButton);
        this.statusRow.add_suffix(this.checkButton);
        this.updateGroup.add(this.statusRow);

        // Nhóm Thông tin & Liên kết
        this.linksGroup = new Adw.PreferencesGroup({title: tr(this._lang, 'grp_support')});
        this.add(this.linksGroup);

        this.authorRow = new Adw.ActionRow({
            title: tr(this._lang, 'about_author'),
            subtitle: 'hotamago',
        });
        this.linksGroup.add(this.authorRow);

        this.licenseRow = new Adw.ActionRow({
            title: tr(this._lang, 'about_license'),
            subtitle: 'MIT',
        });
        this.linksGroup.add(this.licenseRow);

        this.kofiRow = new Adw.ActionRow({
            title: tr(this._lang, 'link_kofi_title'),
            subtitle: tr(this._lang, 'link_kofi_sub'),
            activatable: true,
        });
        this.kofiRow.add_suffix(new Gtk.Image({icon_name: 'go-next-symbolic', valign: Gtk.Align.CENTER}));
        this.kofiRow.connect('activated', () => openUri(KOFI_URL));
        this.linksGroup.add(this.kofiRow);

        this.githubRow = new Adw.ActionRow({
            title: tr(this._lang, 'link_github_title'),
            subtitle: GITHUB_URL,
            activatable: true,
        });
        this.githubRow.add_suffix(new Gtk.Image({icon_name: 'go-next-symbolic', valign: Gtk.Align.CENTER}));
        this.githubRow.connect('activated', () => openUri(GITHUB_URL));
        this.linksGroup.add(this.githubRow);

        this.issuesRow = new Adw.ActionRow({
            title: tr(this._lang, 'link_issues_title'),
            subtitle: ISSUES_URL,
            activatable: true,
        });
        this.issuesRow.add_suffix(new Gtk.Image({icon_name: 'go-next-symbolic', valign: Gtk.Align.CENTER}));
        this.issuesRow.connect('activated', () => openUri(ISSUES_URL));
        this.linksGroup.add(this.issuesRow);

        if (this._client) {
            this._client.connect('daemon-changed', (_c, running) => {
                this.checkButton.sensitive = running && !this._checking;
                if (running)
                    this._reload();
            });
            this._reload();
        }
    }

    setLanguage(lang) {
        this._lang = lang === 'en' ? 'en' : 'vi';
        this.title = tr(this._lang, 'tab_about');
        this._taglineLabel.label = tr(this._lang, 'about_tagline');
        this.updateGroup.title = tr(this._lang, 'grp_updates');
        this.statusRow.title = tr(this._lang, 'upd_status_title');
        this.checkButton.label = tr(this._lang, 'btn_check_update');
        this.openReleaseButton.label = tr(this._lang, 'btn_download_update');
        this.linksGroup.title = tr(this._lang, 'grp_support');
        this.authorRow.title = tr(this._lang, 'about_author');
        this.licenseRow.title = tr(this._lang, 'about_license');
        this.kofiRow.title = tr(this._lang, 'link_kofi_title');
        this.kofiRow.subtitle = tr(this._lang, 'link_kofi_sub');
        this.githubRow.title = tr(this._lang, 'link_github_title');
        this.issuesRow.title = tr(this._lang, 'link_issues_title');
        this._renderStatus();
    }

    async _reload() {
        try {
            await this._client.ready();
            this.checkButton.sensitive = this._client.running && !this._checking;
            if (!this._client.running)
                return;
            const [gen] = await this._client.getGeneral();
            this._applyGeneral(gen);
        } catch (_e) {
            // Bỏ qua nếu daemon cũ chưa có GetGeneral
        }
    }

    async checkNow() {
        if (!this._client || this._checking)
            return;
        this._checking = true;
        this.checkButton.sensitive = false;
        this.statusRow.subtitle = tr(this._lang, 'upd_checking');
        try {
            const [gen] = await this._client.checkUpdate();
            this._applyGeneral(gen);
        } catch (e) {
            this.statusRow.subtitle = tr(this._lang, 'upd_error', {error: e.message});
        } finally {
            this._checking = false;
            this.checkButton.sensitive = !!this._client.running;
        }
    }

    _applyGeneral(gen) {
        this._general = gen;
        if (gen?.current_version)
            this._versionBadge.label = `v${gen.current_version}`;
        this._renderStatus();
    }

    _renderStatus() {
        const g = this._general;
        if (!g) {
            this.statusRow.subtitle = tr(this._lang, 'upd_not_checked');
            this.openReleaseButton.visible = false;
            return;
        }
        if (g.update_available && g.latest_version) {
            this.statusRow.subtitle = tr(this._lang, 'upd_available', {version: g.latest_version});
            this.openReleaseButton.visible = true;
        } else if (g.update_error) {
            this.statusRow.subtitle = tr(this._lang, 'upd_error', {error: g.update_error});
            this.openReleaseButton.visible = false;
        } else if (g.latest_version) {
            this.statusRow.subtitle = tr(this._lang, 'upd_up_to_date');
            this.openReleaseButton.visible = false;
        } else {
            this.statusRow.subtitle = tr(this._lang, 'upd_not_checked');
            this.openReleaseButton.visible = false;
        }
    }
});
