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
import {Overlay} from './lib/overlay.js';
import {ShellService} from './lib/shellService.js';

const KEYBINDING = 'activate-shortcut';

export default class IsletExtension extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._ifaceSettings = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});

        this._overlay = new Overlay(this._readOptions());
        this._overlay.connect('cancel-requested', () => this._daemonCall(d => d.cancel()));
        this._overlay.connect('respond', (_o, id, choice) => this._daemonCall(d => d.respond(id, choice)));
        this._overlay.connect('visibility-changed', (_o, visible) => this._onOverlayVisible(visible));

        this._daemon = new DaemonClient();
        this._daemon.connect('appeared', (_d, state) => {
            if (state && state !== 'idle')
                this._overlay.setState(state, {});
        });
        this._daemon.connect('vanished', () => this._overlay.collapse());
        this._daemon.connect('state-changed', (_d, state, data) => this._overlay.setState(state, data));
        this._daemon.connect('level', (_d, level) => this._overlay.setLevel(level));
        this._daemon.connect('transcript', (_d, text, final) => this._overlay.setTranscript(text, final));
        this._daemon.connect('reply-delta', (_d, text) => this._overlay.appendReply(text));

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
                this._overlay.configure(this._readOptions());
                this._applyTheme();
            }),
        ];
        this._ifaceId = this._ifaceSettings.connect('changed::color-scheme', () => this._applyTheme());
        this._applyTheme();

        this._escAction = Meta.KeyBindingAction.NONE;
        this._unredirectDisabled = false;
        this._blockingBanners = false;
        this._accelId = global.display.connect('accelerator-activated', (_d, action) => {
            if (action === this._escAction && this._escAction !== Meta.KeyBindingAction.NONE)
                this._overlay.dismiss();
        });
    }

    disable() {
        Main.wm.removeKeybinding(KEYBINDING);
        global.display.disconnect(this._accelId);
        this._ungrabEscape();
        this._setUnredirect(true);
        this._setBannersBlocked(false);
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
            resultTimeout: s.get_int('result-timeout-ms'),
            replyMinTimeout: s.get_int('reply-min-timeout-ms'),
            replyMaxTimeout: s.get_int('reply-max-timeout-ms'),
        };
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
            this._overlay.showLocalError('Daemon Islet chưa chạy');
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
        if (visible)
            this._grabEscape();
        else
            this._ungrabEscape();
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
