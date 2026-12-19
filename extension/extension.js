// Islet: giao diện "hòn đảo" và các hành động trong shell cho daemon trợ lý giọng nói Islet.
// Daemon (Rust) quyết định mọi logic; extension chỉ vẽ trạng thái, nhận phím/bấm và làm việc mà chỉ shell làm được.
// Hợp đồng D-Bus: docs/design.md.

import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {createActions} from './lib/actions.js';
import {DaemonClient} from './lib/daemon.js';
import {resolveLang, tr} from './lib/i18n.js';
import {IsletIndicator} from './lib/indicator.js';
import {Overlay} from './lib/overlay.js';
import {ShellService} from './lib/shellService.js';

const KEYBINDING = 'activate-shortcut';

export default class IsletExtension extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._ifaceSettings = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});

        this._overlay = new Overlay(this._readOptions());
        this._overlay.connect('cancel-requested', () => this._daemonCall(d => d.cancel()));
        this._overlay.connect('stop-speaking-requested', () => this._daemonCall(d => d.stopSpeaking()));
        this._overlay.connect('submit-text', (_o, text) => this._daemonCall(d => d.submitText(text)));
        this._overlay.connect('activate-requested', () => this._daemonCall(d => d.activate()));
        this._overlay.connect('respond', (_o, id, choice) => this._daemonCall(d => d.respond(id, choice)));
        this._overlay.connect('visibility-changed', (_o, visible) => this._onOverlayVisible(visible));
        this._overlay.connect('card-hover', (_o, hovered) => {
            this._syncCopyKey(hovered && this._overlay.visible && this._overlay.hasReply && !this._overlay.isEditing);
        });

        this._daemon = new DaemonClient();
        this._daemon.connect('appeared', (_d, state) => {
            if (state && state !== 'idle')
                this._overlay.setState(state, {});
        });
        this._daemon.connect('vanished', () => this._overlay.daemonGone());
        this._daemon.connect('state-changed', (_d, state, data) => {
            this._overlay.setState(state, data);
            this._syncConfirmKey(this._overlay.visible && state === 'confirm');
        });
        this._daemon.connect('level', (_d, level) => this._overlay.setLevel(level));
        this._daemon.connect('transcript', (_d, text, final) => this._overlay.setTranscript(text, final));
        this._daemon.connect('reply-delta', (_d, text) => this._overlay.appendReply(text));
        this._daemon.connect('speaking', (_d, speaking) => this._overlay.setSpeaking(speaking));
        this._daemon.connect('update-available', (_d, version, url) => this._onUpdateAvailable(version, url));

        this._service = new ShellService({
            daemonOwner: () => this._daemon.owner,
            actions: createActions({hideIsland: hidden => this._overlay.setCaptureHidden(hidden)}),
        });

        Main.wm.addKeybinding(KEYBINDING, this._settings,
            Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
            Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW | Shell.ActionMode.POPUP,
            () => this._onShortcut());

        this._settingsIds = [
            this._settings.connect('changed', () => {
                const opts = this._readOptions();
                this._overlay.configure(opts);
                this._overlay.setLanguage(opts.lang);
                this._indicator?.setLanguage(opts.lang);
                this._applyTheme();
                this._syncIndicator();
            }),
        ];
        this._ifaceId = this._ifaceSettings.connect('changed::color-scheme', () => this._applyTheme());
        this._applyTheme();
        this._indicator = null;
        this._syncIndicator();

        this._escAction = Meta.KeyBindingAction.NONE;
        this._returnAction = Meta.KeyBindingAction.NONE;
        this._copyAction = Meta.KeyBindingAction.NONE;
        this._unredirectDisabled = false;
        this._blockingBanners = false;
        this._accelId = global.display.connect('accelerator-activated', (_d, action) => {
            if (action === this._escAction && this._escAction !== Meta.KeyBindingAction.NONE) {
                if (this._overlay.isEditing)
                    this._overlay.cancelEdit();
                else
                    this._overlay.dismiss();
            } else if (action === this._returnAction && this._returnAction !== Meta.KeyBindingAction.NONE) {
                this._overlay.confirmDefault();
            } else if (action === this._copyAction && this._copyAction !== Meta.KeyBindingAction.NONE) {
                if (this._overlay.isCardHovered && this._overlay.hasReply && !this._overlay.isEditing)
                    this._overlay.copyReply();
            }
        });
    }

    disable() {
        Main.wm.removeKeybinding(KEYBINDING);
        global.display.disconnect(this._accelId);
        this._ungrabOverlayKeys();
        this._setUnredirect(true);
        this._setBannersBlocked(false);
        this._destroyIndicator();
        for (const id of this._settingsIds)
            this._settings.disconnect(id);
        this._ifaceSettings.disconnect(this._ifaceId);
        this._service.destroy();
        this._daemon.destroy();
        this._overlay.destroy();
        this._service = this._daemon = this._overlay = null;
        this._settings = this._ifaceSettings = null;
    }

    _readOptions() {
        const s = this._settings;
        return {
            topOffset: s.get_int('top-offset'),
            avatar: s.get_string('avatar'),
            lang: resolveLang(s.get_string('language')),
        };
    }

    _onUpdateAvailable(version, url) {
        const lang = resolveLang(this._settings.get_string('language'));
        this._indicator?.setUpdateAvailable(version, url);
        try {
            Main.notify(
                tr(lang, 'update_notif_title', {version}),
                tr(lang, 'update_notif_body'),
            );
        } catch (e) {
            console.warn(`Islet: hiện thông báo cập nhật lỗi: ${e.message}`);
        }
    }

    _syncIndicator() {
        const want = this._settings.get_boolean('show-indicator');
        if (want && !this._indicator) {
            this._indicator = new IsletIndicator({
                daemon: this._daemon,
                lang: resolveLang(this._settings.get_string('language')),
                onActivate: () => this._daemonCall(d => d.activate()),
                onType: () => this._overlay?.openTextInput(),
                onOpenPrefs: () => {
                    try {
                        this.openPreferences();
                    } catch (e) {
                        console.warn(`Islet: mở cửa sổ Cài đặt lỗi: ${e.message}`);
                    }
                },
            });
            Main.panel.addToStatusArea('islet', this._indicator, 0, 'right');
        } else if (!want && this._indicator) {
            this._destroyIndicator();
        }
    }

    _destroyIndicator() {
        if (this._indicator) {
            this._indicator.destroy();
            this._indicator = null;
        }
    }

    _applyTheme() {
        const theme = this._settings.get_string('theme');
        const light = theme === 'light' ||
            (theme === 'auto' && this._ifaceSettings.get_string('color-scheme') !== 'prefer-dark');
        this._overlay.setLight(light);
    }

    _daemonCall(fn) {
        if (!this._daemon?.connected)
            return;
        fn(this._daemon).catch(e => console.warn(`Islet: gọi daemon lỗi: ${e.message}`));
    }

    _onShortcut() {
        if (!this._daemon.connected) {
            const lang = resolveLang(this._settings.get_string('language'));
            this._overlay.showLocalError(tr(lang, 'ov_daemon_missing'));
            return;
        }
        // Đang nghe/đang làm thì phím tắt là huỷ; đang ẩn hoặc chỉ đang hiện kết quả thì bắt đầu lượt mới.
        const busy = this._overlay.visible && !['idle', 'done', 'error'].includes(this._overlay.state);
        if (busy)
            this._overlay.dismiss();
        else
            this._daemonCall(d => d.activate());
    }

    _onOverlayVisible(visible) {
        if (visible) {
            this._grabEscape();
            this._syncConfirmKey(this._overlay.state === 'confirm');
        } else {
            this._ungrabOverlayKeys();
        }
        // Để hòn đảo hiện được cả trên cửa sổ toàn màn hình (game, video).
        this._setUnredirect(!visible);
        // Thông báo của GNOME cũng hiện ở giữa mép trên: cho chúng chờ tới khi hòn đảo thu lại.
        this._setBannersBlocked(visible);
    }

    _setBannersBlocked(block) {
        // MessageTray chỉ có setter bannerBlocked (không đọc được), nên tự nhớ mình đã chặn hay chưa.
        const tray = Main.messageTray;
        if (block) {
            if (!this._blockingBanners) {
                tray.bannerBlocked = true;
                this._blockingBanners = true;
            }
        } else if (this._blockingBanners) {
            this._blockingBanners = false;
            // Lịch (date menu) cũng chặn thông báo khi mở; đừng gỡ chặn của nó.
            if (!Main.panel.statusArea.dateMenu?.menu?.isOpen)
                tray.bannerBlocked = false;
        }
    }

    // Esc chỉ bị giữ khi hòn đảo đang hiện, để không ảnh hưởng ứng dụng lúc bình thường.
    _grabEscape() {
        if (this._escAction !== Meta.KeyBindingAction.NONE)
            return;
        const action = global.display.grab_accelerator('Escape', Meta.KeyBindingFlags.NONE);
        if (action === Meta.KeyBindingAction.NONE) {
            console.warn('Islet: không giữ được phím Esc');
            return;
        }
        this._escAction = action;
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action),
            Shell.ActionMode.NORMAL | Shell.ActionMode.POPUP);
    }

    _ungrabEscape() {
        if (this._escAction === Meta.KeyBindingAction.NONE)
            return;
        const action = this._escAction;
        this._escAction = Meta.KeyBindingAction.NONE;
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NONE);
        global.display.ungrab_accelerator(action);
    }

    _syncConfirmKey(active) {
        if (active && this._returnAction === Meta.KeyBindingAction.NONE) {
            const action = global.display.grab_accelerator('Return', Meta.KeyBindingFlags.NONE);
            if (action !== Meta.KeyBindingAction.NONE) {
                this._returnAction = action;
                Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action),
                    Shell.ActionMode.NORMAL | Shell.ActionMode.POPUP);
            }
        } else if (!active && this._returnAction !== Meta.KeyBindingAction.NONE) {
            const action = this._returnAction;
            this._returnAction = Meta.KeyBindingAction.NONE;
            Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NONE);
            global.display.ungrab_accelerator(action);
        }
    }

    _syncCopyKey(active) {
        if (active && this._copyAction === Meta.KeyBindingAction.NONE) {
            const action = global.display.grab_accelerator('<Control>c', Meta.KeyBindingFlags.NONE);
            if (action !== Meta.KeyBindingAction.NONE) {
                this._copyAction = action;
                Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action),
                    Shell.ActionMode.NORMAL | Shell.ActionMode.POPUP);
            }
        } else if (!active && this._copyAction !== Meta.KeyBindingAction.NONE) {
            const action = this._copyAction;
            this._copyAction = Meta.KeyBindingAction.NONE;
            Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NONE);
            global.display.ungrab_accelerator(action);
        }
    }

    _ungrabOverlayKeys() {
        this._ungrabEscape();
        this._syncConfirmKey(false);
        this._syncCopyKey(false);
    }

    _setUnredirect(enabled) {
        if (enabled && this._unredirectDisabled) {
            global.compositor.enable_unredirect();
            this._unredirectDisabled = false;
        } else if (!enabled && !this._unredirectDisabled) {
            global.compositor.disable_unredirect();
            this._unredirectDisabled = true;
        }
    }
}
